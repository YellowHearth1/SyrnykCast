//! Clips cut from a recording (requirements В-733, В-734): a viewer who went back in a broadcast,
//! or watches a finished recording, saves a moment of up to five minutes as an MP4 file on their
//! device. The pictures are copied, not re-encoded, so a clip costs the server a fraction of a
//! second. Such a clip begins at the chosen moment: the pictures from the keyframe before it are in the
//! file too, marked as not to be shown. On request only, a clip from a recording
//! of lower quality is made taller (480p → 1080p) by FFmpeg's Lanczos scaling with sharpening, in
//! the background on two cores at the lowest priority. Scaling adds no real detail: it only looks
//! better than the browser's own enlargement.
//!
//! The sources are the complete parts of a recording and, while a broadcast is recorded, its live
//! window (the last minutes, [`crate::live_window`]).

use crate::live_window::{LIVE_FOLDER, LIVE_INIT, read_window};
use crate::record::read_parts;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The longest clip, in seconds: the ceiling of the owner's choice (requirement В-119). The site
/// itself allows a minute unless the owner chooses more.
pub const MAX_CLIP_SECONDS: f64 = 300.0;
/// The shortest clip.
pub const MIN_CLIP_SECONDS: f64 = 1.0;
/// Heights a clip may be scaled to.
pub const UPSCALE_HEIGHTS: &[u32] = &[720, 1080, 1440];
/// Cores the scaling encoder may use, so a clip never takes the processor from the broadcast.
const ENCODER_THREADS: &str = "2";

/// Why a clip cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipError {
    /// Shorter than a second, longer than five minutes, or backwards.
    Length,
    /// The moments are not in the recording (any more).
    Outside,
    /// A file could not be read or written.
    Files,
}

/// Where the pictures of a clip come from: FFmpeg's input options.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipInput {
    /// Options before and with `-i`.
    pub args: Vec<String>,
    /// Length of the clip in seconds.
    pub seconds: f64,
}

/// Prepares the input of a clip from `start` to `end` (seconds on the recording's timeline) of the
/// recording in `folder`, writing a list or a joined window into `scratch`, a folder of its own.
///
/// # Errors
/// [`ClipError`] says why the clip cannot be made.
pub fn prepare(
    folder: &Path,
    start: f64,
    end: f64,
    scratch: &Path,
) -> Result<ClipInput, ClipError> {
    let seconds = end - start;
    if !(start.is_finite() && end.is_finite())
        || start < 0.0
        || !(MIN_CLIP_SECONDS..=MAX_CLIP_SECONDS + 0.001).contains(&seconds)
    {
        return Err(ClipError::Length);
    }
    let parts = read_parts(folder);
    if parts.last().is_some_and(|last| end <= last.end + 0.05) {
        return from_parts(folder, &parts, start, end, scratch);
    }
    from_window(folder, start, end, scratch)
}

/// A list for FFmpeg's concat reader: the parts that hold the moments, and where in them to begin.
///
/// The beginning is asked for by time and not as the list's own `inpoint`: that one falls back to the
/// keyframe before it without a word, so the clip came early, and its end, the very moment somebody
/// wanted to keep, was missing by as much. Now the pictures from the keyframe to the beginning stay in
/// the file for the decoder, marked as not to be shown.
fn from_parts(
    folder: &Path,
    parts: &[crate::record::Part],
    start: f64,
    end: f64,
    scratch: &Path,
) -> Result<ClipInput, ClipError> {
    let used: Vec<_> = parts
        .iter()
        .filter(|part| part.end > start && part.start < end)
        .collect();
    let Some(first) = used.first() else {
        return Err(ClipError::Outside);
    };
    let mut list = String::from("ffconcat version 1.0\n");
    for part in &used {
        // Part names are FFmpeg's own (`read_parts` checks them); the path has no quote to escape
        // unless the data folder has one.
        let path = folder.join(&part.file);
        let quoted = path.to_string_lossy().replace('\'', "'\\''");
        list.push_str(&format!("file '{quoted}'\n"));
        list.push_str(&format!("duration {:.6}\n", part.end - part.start));
    }
    let path = scratch.join("list.ffconcat");
    std::fs::write(&path, list).map_err(|_| ClipError::Files)?;
    Ok(ClipInput {
        args: [
            "-ss".to_owned(),
            format!("{:.3}", (start - first.start).max(0.0)),
        ]
        .into_iter()
        .chain(strings(&["-f", "concat", "-safe", "0", "-i"]))
        .chain([path.to_string_lossy().into_owned()])
        .collect(),
        seconds: end - start,
    })
}

/// The window's init piece and the pieces that hold the moments, joined into one fragmented MP4.
fn from_window(
    folder: &Path,
    start: f64,
    end: f64,
    scratch: &Path,
) -> Result<ClipInput, ClipError> {
    let window = read_window(folder).ok_or(ClipError::Outside)?;
    let used: Vec<_> = window
        .pieces
        .iter()
        .filter(|piece| piece.end > start && piece.start < end)
        .collect();
    let (Some(first), Some(last)) = (used.first(), used.last()) else {
        return Err(ClipError::Outside);
    };
    if first.start > start + 0.05 || last.end < end - 0.05 {
        return Err(ClipError::Outside);
    }
    let live = folder.join(LIVE_FOLDER);
    let path = scratch.join("window.mp4");
    let mut joined = std::fs::File::create(&path).map_err(|_| ClipError::Files)?;
    // FFmpeg may delete a piece as the window moves on: a missing piece fails the clip.
    for name in std::iter::once(LIVE_INIT).chain(used.iter().map(|piece| piece.file.as_str())) {
        let bytes = std::fs::read(live.join(name)).map_err(|_| ClipError::Outside)?;
        joined.write_all(&bytes).map_err(|_| ClipError::Files)?;
    }
    Ok(ClipInput {
        args: vec![
            "-ss".to_owned(),
            format!("{:.3}", start - first.start),
            "-i".to_owned(),
            path.to_string_lossy().into_owned(),
        ],
        seconds: end - start,
    })
}

/// Prepares the input of a clip from the clip buffer's bytes (requirement В-119): `chunks` make
/// one fragmented MP4, written into `scratch`, and the clip starts `offset` seconds into it.
///
/// # Errors
/// [`ClipError::Length`] for a wrong length, [`ClipError::Files`] when the file is not written.
pub fn from_chunks(
    chunks: &[std::sync::Arc<[u8]>],
    offset: f64,
    seconds: f64,
    scratch: &Path,
) -> Result<ClipInput, ClipError> {
    if !(offset.is_finite() && offset >= 0.0)
        || !(MIN_CLIP_SECONDS..=MAX_CLIP_SECONDS + 0.001).contains(&seconds)
    {
        return Err(ClipError::Length);
    }
    let path = scratch.join("buffer.mp4");
    let mut joined = std::fs::File::create(&path).map_err(|_| ClipError::Files)?;
    for chunk in chunks {
        joined.write_all(chunk).map_err(|_| ClipError::Files)?;
    }
    Ok(ClipInput {
        args: vec![
            "-ss".to_owned(),
            format!("{offset:.3}"),
            "-i".to_owned(),
            path.to_string_lossy().into_owned(),
        ],
        seconds,
    })
}

/// FFmpeg's whole command line for a clip into `output`: pictures copied, or scaled to `upscale`
/// pixels high with Lanczos and sharpening; the sound as AAC, which every phone and editor plays.
#[must_use]
pub fn ffmpeg_args(input: &ClipInput, upscale: Option<u32>, output: &Path) -> Vec<String> {
    let mut args = strings(&["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]);
    args.extend(input.args.iter().cloned());
    args.extend(strings(&["-map", "0:v:0", "-map", "0:a:0?", "-t"]));
    args.push(format!("{:.3}", input.seconds));
    match upscale {
        Some(height) => {
            args.push("-vf".to_owned());
            args.push(format!(
                "scale=-2:{height}:flags=lanczos,unsharp=5:5:0.6:5:5:0.0"
            ));
            args.extend(strings(&[
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "20",
                "-pix_fmt",
                "yuv420p",
                "-threads",
                ENCODER_THREADS,
            ]));
        }
        None => args.extend(strings(&["-c:v", "copy"])),
    }
    args.extend(strings(&[
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
    ]));
    args.push(output.to_string_lossy().into_owned());
    args
}

/// A program that runs FFmpeg at the lowest priority, when the system has one.
#[must_use]
pub fn low_priority() -> Option<PathBuf> {
    ["/usr/bin/nice", "/bin/nice"]
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("syrnyk-clip-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ffmpeg_found() -> bool {
        Command::new("ffmpeg").arg("-version").output().is_ok()
    }

    /// A small recording folder made the way the recorder makes it: parts and the live window.
    fn recording(dir: &Path) -> PathBuf {
        recorded(dir, "testsrc2=size=320x180:rate=30", 30)
    }

    /// The same of this picture, with a keyframe every so many frames.
    fn recorded(dir: &Path, picture: &str, keyframes: u32) -> PathBuf {
        let folder = dir.join("rec");
        std::fs::create_dir_all(folder.join(LIVE_FOLDER)).unwrap();
        // The recorder's own two outputs: parts of 8 s and the window.
        let outputs = crate::record::ffmpeg_args(8, &crate::record::RecordQuality::default())
            .pop()
            .unwrap();
        let status = Command::new("ffmpeg")
            .current_dir(&folder)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi"])
            .args(["-i", picture, "-f", "lavfi"])
            .args(["-i", "sine=frequency=440:sample_rate=48000", "-t", "24"])
            .args([
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
            ])
            .args(["-g", &keyframes.to_string()])
            .args(["-c:a", "libopus", "-b:a", "64k", "-f", "tee", &outputs])
            .status()
            .unwrap();
        assert!(status.success());
        folder
    }

    fn duration(path: &Path) -> f64 {
        let output = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
            ])
            .arg(path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .unwrap()
    }

    fn height(path: &Path) -> u32 {
        let output = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=height",
                "-of",
                "csv=p=0",
            ])
            .arg(path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .unwrap()
    }

    #[test]
    fn lengths_outside_one_second_to_five_minutes_are_refused() {
        let dir = scratch("length");
        for (start, end) in [
            (5.0, 5.5),
            (0.0, 301.0),
            (10.0, 5.0),
            (-1.0, 3.0),
            (f64::NAN, 3.0),
        ] {
            assert_eq!(
                prepare(&dir, start, end, &dir),
                Err(ClipError::Length),
                "{start}..{end}"
            );
        }
        assert_eq!(prepare(&dir, 0.0, 5.0, &dir), Err(ClipError::Outside));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The second of the recording that a frame of the clip shows: the picture grows lighter by the same
    /// step every second.
    fn second_shown(clip: &Path, seek: &[&str]) -> u8 {
        let output = Command::new("ffmpeg")
            .args(["-v", "error"])
            .args(seek)
            .arg("-i")
            .arg(clip)
            .args([
                "-frames:v",
                "1",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "rawvideo",
                "-",
            ])
            .output()
            .unwrap();
        (output.stdout[0] - 16 + 4) / 8
    }

    #[test]
    fn a_clip_holds_the_chosen_moment_however_rare_the_keyframes_are() {
        if !ffmpeg_found() {
            return;
        }
        let dir = scratch("moment");
        let folder = recorded(
            &dir,
            "color=s=64x36:r=30,geq=lum='16+8*floor(T)':cb=128:cr=128",
            // OBS left to itself makes one in four to eight seconds.
            120,
        );
        let window = read_window(&folder).unwrap();
        for (from_parts, start, end, seconds) in [
            (true, 5.5, 8.4, (5, 8)),
            (true, 3.0, 12.5, (3, 12)),
            (true, 0.0, 2.0, (0, 1)),
            (false, 17.5, 20.5, (17, 20)),
        ] {
            let input = if from_parts {
                prepare(&folder, start, end, &dir)
            } else {
                from_window(&folder, start, end, &dir)
            };
            let out = dir.join("clip.mp4");
            let status = Command::new("ffmpeg")
                .args(ffmpeg_args(&input.unwrap(), None, &out))
                .status()
                .unwrap();
            assert!(status.success());
            let shown = (
                second_shown(&out, &[]),
                second_shown(&out, &["-sseof", "-0.2"]),
            );
            assert_eq!(shown, seconds, "{start}..{end} of {window:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clips_come_from_parts_and_from_the_window_and_can_be_made_taller() {
        if !ffmpeg_found() {
            return;
        }
        let dir = scratch("cut");
        let folder = recording(&dir);
        // Across two complete parts: copied, about five seconds.
        let input = prepare(&folder, 6.0, 11.0, &dir).unwrap();
        assert_eq!(input.args[..4], ["-ss", "6.000", "-f", "concat"]);
        let out = dir.join("parts.mp4");
        let status = Command::new("ffmpeg")
            .args(ffmpeg_args(&input, None, &out))
            .status()
            .unwrap();
        assert!(status.success());
        assert!((duration(&out) - 5.0).abs() < 1.1, "{}", duration(&out));
        assert_eq!(height(&out), 180);
        // The newest seconds from the window, made taller. Here the window outlives FFmpeg (the
        // recorder would delete it), so it is asked for directly.
        let window = read_window(&folder).unwrap();
        let newest = window.pieces.last().unwrap();
        let input = from_window(&folder, newest.end - 3.0, newest.end, &dir).unwrap();
        assert_eq!(input.args[0], "-ss");
        let taller = dir.join("taller.mp4");
        let status = Command::new("ffmpeg")
            .args(ffmpeg_args(&input, Some(720), &taller))
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(height(&taller), 720);
        assert!(
            (duration(&taller) - 3.0).abs() < 1.1,
            "{}",
            duration(&taller)
        );
        // The window keeps two minutes more than a part, so this short recording is all in it;
        // moments not recorded yet are outside.
        assert_eq!(
            from_window(&folder, newest.end + 2.0, newest.end + 5.0, &dir),
            Err(ClipError::Outside)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
