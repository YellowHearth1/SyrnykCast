//! Checks and compresses pictures so one oversized file cannot slow down everybody's chat.

use crate::aside;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

/// Largest file accepted for automatic compression.
pub const MAX_UPLOAD_BYTES: usize = 64 * 1024 * 1024;
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(60);
/// Address space one picture's FFmpeg may take (В-713). The largest allowed picture (40 Mp) took
/// under 1 GiB on every path, measured 17.12.2026 with FFmpeg 6.1; a crafted file that tries to
/// take more fails instead of starving the stream and the chat of memory.
const FFMPEG_MEMORY_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Threads of one picture's FFmpeg: decoding, filters and encoding each take two, not one per core,
/// so the memory cap holds on any machine.
const FFMPEG_THREADS: [&str; 6] = [
    "-threads",
    "2",
    "-filter_threads",
    "2",
    "-filter_complex_threads",
    "2",
];

/// Runs a picture's FFmpeg with its memory capped by [`FFMPEG_MEMORY_BYTES`].
///
/// The cap is set on the child right after it starts: without `unsafe` code it cannot be set
/// before `exec`, but FFmpeg only allocates the picture after it has read the file's header.
/// If the system refuses the cap (an old kernel or a strict syscall filter), FFmpeg still runs
/// within the timeout and the pixel limits, and the log says why.
async fn run_capped(command: &mut Command) -> std::io::Result<std::process::ExitStatus> {
    let mut child = aside::spawn(command, aside::LATER)?;
    cap_memory(child.id());
    child.wait().await
}

#[cfg(target_os = "linux")]
fn cap_memory(child: Option<u32>) {
    use rustix::process::{Pid, Resource, Rlimit, prlimit};
    // A child that already ended has no id; there is nothing left to cap.
    let Some(pid) = child
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw)
    else {
        return;
    };
    let cap = Rlimit {
        current: Some(FFMPEG_MEMORY_BYTES),
        maximum: Some(FFMPEG_MEMORY_BYTES),
    };
    if let Err(error) = prlimit(Some(pid), Resource::As, cap) {
        tracing::warn!(%error, "could not cap the memory of FFmpeg for a picture");
    }
}

#[cfg(not(target_os = "linux"))]
fn cap_memory(_child: Option<u32>) {}

/// What a picture is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageKind {
    /// Chat emoji.
    Emote,
    /// Channel picture.
    Avatar,
    /// Wide channel background.
    Banner,
    /// Cover of the current game.
    Cover,
    /// Picture or animated GIF of an on-screen alert.
    Alert,
    /// A chat sticker, still or animated.
    Sticker,
    /// The picture of a link preview in chat, kept small (В-461).
    Preview,
    /// The picture of a panel under the stream (В-572), kept in its own shape.
    Panel,
}

/// Limits of one kind of picture, also shown to people who prepare files themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ImageLimits {
    /// Output width.
    pub width: u32,
    /// Output height.
    pub height: u32,
    /// Size limit without animation.
    pub static_bytes: usize,
    /// Size limit with animation.
    pub animated_bytes: usize,
}

impl ImageKind {
    /// Limits for this kind. An emoji is shown at 28 pixels, so 112 stays sharp on 4x screens.
    #[must_use]
    pub const fn limits(self) -> ImageLimits {
        match self {
            Self::Emote => ImageLimits {
                width: 112,
                height: 112,
                static_bytes: 48 * 1024,
                animated_bytes: 256 * 1024,
            },
            Self::Avatar => ImageLimits {
                width: 256,
                height: 256,
                static_bytes: 96 * 1024,
                animated_bytes: 96 * 1024,
            },
            Self::Banner => ImageLimits {
                width: 1600,
                height: 400,
                static_bytes: 320 * 1024,
                animated_bytes: 320 * 1024,
            },
            // Shown about 120 pixels wide, so this stays sharp on 3x screens.
            Self::Cover => ImageLimits {
                width: 360,
                height: 540,
                static_bytes: 64 * 1024,
                animated_bytes: 64 * 1024,
            },
            // Alerts sit on a 1080p canvas at about 300 pixels; animated ones are the usual case.
            Self::Alert => ImageLimits {
                width: 600,
                height: 600,
                static_bytes: 400 * 1024,
                animated_bytes: 3 * 1024 * 1024,
            },
            // Stickers are shown about 128 pixels tall and open bigger on a press; 512 stays sharp.
            // A link preview sits under a chat message at about 240 pixels wide.
            Self::Preview => ImageLimits {
                width: 480,
                height: 320,
                static_bytes: 96 * 1024,
                animated_bytes: 1536 * 1024,
            },
            Self::Sticker => ImageLimits {
                width: 512,
                height: 512,
                static_bytes: 512 * 1024,
                animated_bytes: 2 * 1024 * 1024,
            },
            // A panel is about 320 pixels wide, or the whole row when it is wide; 960 stays sharp.
            Self::Panel => ImageLimits {
                width: 960,
                height: 960,
                static_bytes: 256 * 1024,
                animated_bytes: 256 * 1024,
            },
        }
    }

    /// Animation is kept for emoji, stickers and alerts; other pictures keep their first frame.
    #[must_use]
    pub const fn keeps_animation(self) -> bool {
        matches!(
            self,
            Self::Emote | Self::Alert | Self::Sticker | Self::Preview
        )
    }
}

/// Facts read from a picture's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ImageInfo {
    /// Media type.
    pub mime: &'static str,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Has more than one frame.
    pub animated: bool,
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        bytes.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let part = bytes.get(at..at + 3)?;
    Some(u32::from(part[0]) | u32::from(part[1]) << 8 | u32::from(part[2]) << 16)
}

fn inspect_png(bytes: &[u8]) -> Option<ImageInfo> {
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let animated = bytes.windows(4).take(4096).any(|window| window == b"acTL");
    Some(ImageInfo {
        mime: "image/png",
        width: be32(bytes, 16)?,
        height: be32(bytes, 20)?,
        animated,
    })
}

/// Walks GIF blocks far enough to count image frames; two are enough to call it animated.
fn gif_is_animated(bytes: &[u8]) -> Option<bool> {
    let flags = *bytes.get(10)?;
    let mut at = 13
        + if flags & 0x80 != 0 {
            3 * (1_usize << ((flags & 7) + 1))
        } else {
            0
        };
    let skip_blocks = |mut at: usize| -> Option<usize> {
        loop {
            let size = usize::from(*bytes.get(at)?);
            at += 1 + size;
            if size == 0 {
                return Some(at);
            }
        }
    };
    let mut frames = 0;
    loop {
        match *bytes.get(at)? {
            0x21 => at = skip_blocks(at + 2)?,
            0x2C => {
                frames += 1;
                if frames > 1 {
                    return Some(true);
                }
                let local = *bytes.get(at + 9)?;
                at += 10
                    + if local & 0x80 != 0 {
                        3 * (1_usize << ((local & 7) + 1))
                    } else {
                        0
                    };
                at = skip_blocks(at + 1)?;
            }
            _ => return Some(false),
        }
    }
}

fn inspect_webp(bytes: &[u8]) -> Option<ImageInfo> {
    let (width, height, animated) = match bytes.get(12..16)? {
        b"VP8X" => {
            let flags = *bytes.get(20)?;
            (
                le24(bytes, 24)? + 1,
                le24(bytes, 27)? + 1,
                flags & 0x02 != 0,
            )
        }
        b"VP8L" => {
            let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
            ((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1, false)
        }
        b"VP8 " => (le16(bytes, 26)? & 0x3FFF, le16(bytes, 28)? & 0x3FFF, false),
        _ => return None,
    };
    Some(ImageInfo {
        mime: "image/webp",
        width,
        height,
        animated,
    })
}

/// Reads format, size and animation from the file itself.
#[must_use]
pub fn inspect(bytes: &[u8]) -> Option<ImageInfo> {
    match crate::avatars::sniff_image(bytes)? {
        "image/png" => inspect_png(bytes),
        "image/gif" => Some(ImageInfo {
            mime: "image/gif",
            width: le16(bytes, 6)?,
            height: le16(bytes, 8)?,
            animated: gif_is_animated(bytes).unwrap_or(false),
        }),
        "image/webp" => inspect_webp(bytes),
        "image/jpeg" => {
            let (width, height) = syrnyk_core::image_clean::jpeg_size(bytes).unwrap_or((0, 0));
            Some(ImageInfo {
                mime: "image/jpeg",
                width,
                height,
                animated: false,
            })
        }
        _ => None,
    }
}

/// Explains why a ready-made file does not meet the requirements.
///
/// # Errors
/// Returns a message for the person uploading the file.
pub fn check_prepared(bytes: &[u8], kind: ImageKind) -> Result<ImageInfo, String> {
    let limits = kind.limits();
    let info = inspect(bytes).ok_or("Підтримуються PNG, GIF і WebP.")?;
    if info.mime == "image/jpeg" {
        return Err("Для готового файлу потрібен PNG, GIF або WebP. JPEG можна завантажити з автоматичним стисканням.".into());
    }
    if info.width == 0
        || info.height == 0
        || info.width > limits.width
        || info.height > limits.height
    {
        return Err(format!(
            "Максимальний розмір: {}×{} пікселів, а у файлу {}×{}.",
            limits.width, limits.height, info.width, info.height
        ));
    }
    let allowed = if info.animated {
        limits.animated_bytes
    } else {
        limits.static_bytes
    };
    if bytes.len() > allowed {
        return Err(format!(
            "Файл завеликий: {} КіБ, дозволено {} КіБ.",
            bytes.len() / 1024,
            allowed / 1024
        ));
    }
    Ok(info)
}

/// Rebuilds an upload from its own parts (`image_clean`) and refuses sizes that would exhaust
/// memory, before FFmpeg decodes anything (В-713). FFmpeg then reads only the cleaned file.
async fn prepare_source(source: &Path) -> Result<ImageInfo, String> {
    let bytes = tokio::fs::read(source)
        .await
        .map_err(|_| "Не вдалося прочитати завантажений файл.")?;
    let cleaned = syrnyk_core::image_clean::clean(&bytes)?;
    let info = inspect(&cleaned.bytes).ok_or("Підтримуються PNG, JPEG, GIF і WebP.")?;
    syrnyk_core::image_clean::check_pixels(info.width, info.height, cleaned.frames)?;
    tokio::fs::write(source, &cleaned.bytes)
        .await
        .map_err(|_| "Не вдалося підготувати файл.")?;
    Ok(info)
}

/// One compression attempt: smaller and lower quality each time.
#[derive(Clone, Copy)]
struct Attempt {
    scale_percent: u32,
    fps: u32,
    quality: u32,
    /// Keeps every pixel; `quality` then sets how hard the encoder tries.
    lossless: bool,
}

const ATTEMPTS: [Attempt; 6] = [
    Attempt {
        scale_percent: 100,
        fps: 20,
        quality: 75,
        lossless: false,
    },
    Attempt {
        scale_percent: 100,
        fps: 15,
        quality: 60,
        lossless: false,
    },
    Attempt {
        scale_percent: 100,
        fps: 12,
        quality: 45,
        lossless: false,
    },
    Attempt {
        scale_percent: 75,
        fps: 10,
        quality: 40,
        lossless: false,
    },
    Attempt {
        scale_percent: 57,
        fps: 8,
        quality: 35,
        lossless: false,
    },
    Attempt {
        scale_percent: 43,
        fps: 6,
        quality: 30,
        lossless: false,
    },
];

/// Effort of the lossless encoder: higher is smaller and slower.
const LOSSLESS_EFFORT: u32 = 80;

/// Emoji and stickers are drawn art that must stay sharp: a still picture is
/// first kept without any loss, and lossy steps never drop below a quality that shows grain.
const SHARP_STILL: [Attempt; 6] = [
    Attempt {
        scale_percent: 100,
        fps: 0,
        quality: LOSSLESS_EFFORT,
        lossless: true,
    },
    Attempt {
        scale_percent: 100,
        fps: 0,
        quality: 95,
        lossless: false,
    },
    Attempt {
        scale_percent: 100,
        fps: 0,
        quality: 90,
        lossless: false,
    },
    Attempt {
        scale_percent: 100,
        fps: 0,
        quality: 85,
        lossless: false,
    },
    Attempt {
        scale_percent: 85,
        fps: 0,
        quality: 82,
        lossless: false,
    },
    Attempt {
        scale_percent: 70,
        fps: 0,
        quality: 80,
        lossless: false,
    },
];

/// Animated emoji and stickers: lossless when it fits, then fewer frames before less detail.
const SHARP_ANIMATED: [Attempt; 7] = [
    Attempt {
        scale_percent: 100,
        fps: 25,
        quality: LOSSLESS_EFFORT,
        lossless: true,
    },
    Attempt {
        scale_percent: 100,
        fps: 25,
        quality: 90,
        lossless: false,
    },
    Attempt {
        scale_percent: 100,
        fps: 20,
        quality: 85,
        lossless: false,
    },
    Attempt {
        scale_percent: 100,
        fps: 15,
        quality: 82,
        lossless: false,
    },
    Attempt {
        scale_percent: 100,
        fps: 12,
        quality: 78,
        lossless: false,
    },
    Attempt {
        scale_percent: 85,
        fps: 12,
        quality: 75,
        lossless: false,
    },
    Attempt {
        scale_percent: 70,
        fps: 10,
        quality: 72,
        lossless: false,
    },
];

/// The steps tried for a kind of picture, best first.
fn ladder(kind: ImageKind, animated: bool) -> &'static [Attempt] {
    match (kind, animated) {
        (ImageKind::Emote | ImageKind::Sticker, false) => &SHARP_STILL,
        (ImageKind::Emote | ImageKind::Sticker, true) => &SHARP_ANIMATED,
        _ => &ATTEMPTS,
    }
}

fn input_format(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "image/png" => "png_pipe",
        "image/gif" => "gif",
        "image/jpeg" => "jpeg_pipe",
        "image/webp" => "webp_pipe",
        _ => return None,
    })
}

/// Frame rate browsers give a GIF whose frames claim 10 ms or less: they show each for 100 ms.
const CLAMPED_GIF_FPS: u32 = 10;

fn filter(kind: ImageKind, attempt: Attempt, animated: bool, retime: bool) -> String {
    let limits = kind.limits();
    let width = limits.width * attempt.scale_percent / 100;
    let height = limits.height * attempt.scale_percent / 100;
    // Retiming spaces frames 100 ms apart, as browsers do for very short delays; otherwise the
    // frame-rate filter can drop every frame and the encoder has nothing to write.
    let frames = match (animated, retime) {
        (false, _) => String::new(),
        (true, false) => format!("fps={},", attempt.fps),
        (true, true) => format!(
            "setpts=N/({CLAMPED_GIF_FPS}*TB),fps={},",
            attempt.fps.min(CLAMPED_GIF_FPS)
        ),
    };
    match kind {
        // Emoji keep their whole picture on a transparent square.
        ImageKind::Emote => format!(
            "{frames}scale={width}:{height}:force_original_aspect_ratio=decrease:flags=lanczos,format=rgba,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=0x00000000"
        ),
        // Stickers keep their own shape and are never enlarged: a small drawing stays crisp, and
        // the browser shows it at the size it needs.
        ImageKind::Sticker | ImageKind::Preview => format!(
            "{frames}scale='min({width},iw)':'min({height},ih)':force_original_aspect_ratio=decrease:flags=lanczos"
        ),
        // Covers, alert and panel pictures keep their whole picture and their own shape.
        ImageKind::Cover | ImageKind::Alert | ImageKind::Panel => format!(
            "{frames}scale={width}:{height}:force_original_aspect_ratio=decrease:flags=lanczos"
        ),
        // Avatars and banners fill their frame.
        ImageKind::Avatar | ImageKind::Banner => format!(
            "{frames}scale={width}:{height}:force_original_aspect_ratio=increase:flags=lanczos,crop={width}:{height}"
        ),
    }
}

/// Most frames of an animation the nudity filter looks at: two a second, so half a minute.
pub const CHECK_FRAMES: usize = 60;
/// Frames a second the nudity filter takes from an animation.
const CHECK_FPS: u32 = 2;
/// Side of a frame for the nudity filter (`nudity::SIDE`).
const CHECK_SIDE: u32 = 320;

/// The four views of a still picture for the nudity filter, stacked into one 320×1280 picture,
/// which is four frames one after another in memory: the whole picture as NudeNet prepares it
/// (scaled to fit, padded with black on the right and at the bottom), then three squares from the
/// start, the middle and the end of the longer side. A small figure on a wide picture is easy to
/// miss at 320 pixels; a classical painting checked on 20.11.2026 scored 0.39 whole and 0.56 in
/// the middle square.
const STILL_VIEWS: &str = "[0:v]format=rgb24,split=4[a][b][c][d];\
[a]scale=320:320:force_original_aspect_ratio=decrease:flags=bilinear,pad=320:320:0:0:black[f0];\
[b]crop='min(iw,ih)':'min(iw,ih)':0:0,scale=320:320:flags=bilinear[f1];\
[c]crop='min(iw,ih)':'min(iw,ih)':'(iw-min(iw,ih))/2':'(ih-min(iw,ih))/2',scale=320:320:flags=bilinear[f2];\
[d]crop='min(iw,ih)':'min(iw,ih)':'iw-min(iw,ih)':'ih-min(iw,ih)',scale=320:320:flags=bilinear[f3];\
[f0][f1][f2][f3]vstack=inputs=4[out]";

/// Prepares frames for the nudity filter (`nudity`): RGB, 320×320. A still picture gives the four
/// views of [`STILL_VIEWS`]; an animation gives up to [`CHECK_FRAMES`] whole frames, prepared as
/// NudeNet does. Uses the same safe FFmpeg call as [`optimize`].
///
/// # Errors
/// Returns a message for the person uploading the file.
pub async fn frames_for_check(ffmpeg: &str, source: &Path, target: &Path) -> Result<(), String> {
    let info = prepare_source(source).await?;
    let format = input_format(info.mime).ok_or("Цей формат не підтримується.")?;
    let mut command = aside::command(ffmpeg, aside::LATER);
    command
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-protocol_whitelist",
            "file",
            "-f",
            format,
            "-i",
        ])
        .arg(source)
        .arg("-an");
    if info.animated {
        command.args([
            "-vf",
            &format!(
                "fps={CHECK_FPS},format=rgb24,scale={CHECK_SIDE}:{CHECK_SIDE}:force_original_aspect_ratio=decrease:flags=bilinear,pad={CHECK_SIDE}:{CHECK_SIDE}:0:0:black"
            ),
            "-frames:v",
            &CHECK_FRAMES.to_string(),
        ]);
    } else {
        command.args([
            "-filter_complex",
            STILL_VIEWS,
            "-map",
            "[out]",
            "-frames:v",
            "1",
        ]);
    }
    command
        .args(FFMPEG_THREADS)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24"])
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    match timeout(FFMPEG_TIMEOUT, run_capped(&mut command)).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(_) => Err("Фільтр не зміг прочитати цю картинку.".into()),
        Err(_) => Err("Картинка перевіряється занадто довго.".into()),
    }
}

/// Compresses a picture with FFmpeg into WebP that fits the limits.
///
/// The input format is forced from the file's real type and only local files are allowed, so a
/// crafted upload cannot make FFmpeg read playlists or other paths.
///
/// # Errors
/// Returns a message for the person uploading the file.
pub async fn optimize(
    ffmpeg: &str,
    source: &Path,
    target: &Path,
    kind: ImageKind,
) -> Result<(), String> {
    let info = prepare_source(source).await?;
    let format = input_format(info.mime).ok_or("Цей формат не підтримується.")?;
    let animated = info.animated && kind.keeps_animation();
    let limit = if animated {
        kind.limits().animated_bytes
    } else {
        kind.limits().static_bytes
    };
    let mut retime = false;
    let mut attempts = ladder(kind, animated).iter().copied().peekable();
    while let Some(attempt) = attempts.peek().copied() {
        let mut command = aside::command(ffmpeg, aside::LATER);
        command
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-protocol_whitelist",
                "file",
                "-f",
                format,
                "-i",
            ])
            .arg(source);
        command.args(["-an", "-vf", &filter(kind, attempt, animated, retime)]);
        command.args(FFMPEG_THREADS);
        if animated {
            command.args(["-c:v", "libwebp_anim", "-loop", "0"]);
        } else {
            command.args(["-frames:v", "1", "-c:v", "libwebp"]);
        }
        // The slowest, smallest setting for still pictures; animations would take too long with it.
        let effort = if animated { "4" } else { "6" };
        command
            .args([
                "-lossless",
                if attempt.lossless { "1" } else { "0" },
                "-compression_level",
                effort,
                "-quality",
                &attempt.quality.to_string(),
                "-f",
                "webp",
            ])
            .arg(target);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        match timeout(FFMPEG_TIMEOUT, run_capped(&mut command)).await {
            Ok(Ok(status)) if status.success() => {}
            // Some GIFs claim 10 ms frames; try once more with the timing browsers use.
            Ok(Ok(_)) if animated && !retime => {
                retime = true;
                continue;
            }
            Ok(Ok(_)) | Ok(Err(_)) => return Err("FFmpeg не зміг обробити цей файл.".into()),
            Err(_) => return Err("Файл обробляється занадто довго.".into()),
        }
        let size = tokio::fs::metadata(target)
            .await
            .map_err(|_| "FFmpeg не створив результат.")?
            .len();
        if usize::try_from(size).is_ok_and(|size| size <= limit) {
            return Ok(());
        }
        attempts.next();
    }
    Err(format!(
        "Не вдалося стиснути файл до {} КіБ. Спробуйте коротшу або простішу анімацію.",
        limit / 1024
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_pictures_ffmpeg_cannot_take_more_memory_than_its_cap() {
        let mut child = Command::new("sleep")
            .arg("5")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        cap_memory(child.id());
        let limits =
            std::fs::read_to_string(format!("/proc/{}/limits", child.id().unwrap())).unwrap();
        let line = limits
            .lines()
            .find(|line| line.starts_with("Max address space"))
            .unwrap();
        let cap = FFMPEG_MEMORY_BYTES.to_string();
        assert_eq!(
            line.split_whitespace().filter(|word| *word == cap).count(),
            2,
            "soft and hard limit: {line}"
        );
        child.kill().await.unwrap();
        // A child that has ended is left alone.
        cap_memory(None);
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        out.extend(width.to_be_bytes());
        out.extend(height.to_be_bytes());
        out
    }

    fn gif(frames: usize) -> Vec<u8> {
        let mut out = b"GIF89a".to_vec();
        out.extend([2, 0, 3, 0, 0, 0, 0]);
        for _ in 0..frames {
            out.push(0x2C);
            out.extend([0; 8]);
            out.push(0);
            out.extend([2, 1, 0, 0]);
        }
        out.push(0x3B);
        out
    }

    #[test]
    fn emoji_and_stickers_try_lossless_first_and_never_turn_grainy() {
        for kind in [ImageKind::Emote, ImageKind::Sticker] {
            for animated in [false, true] {
                let steps = ladder(kind, animated);
                assert!(
                    steps[0].lossless && steps[0].scale_percent == 100,
                    "{kind:?}"
                );
                assert!(
                    steps.iter().all(|step| step.lossless || step.quality >= 70),
                    "{kind:?}"
                );
            }
        }
        assert!(!ladder(ImageKind::Banner, false)[0].lossless);
        let sticker = filter(ImageKind::Sticker, SHARP_STILL[0], false, false);
        assert!(
            sticker.contains("min(512,iw)"),
            "small stickers are not enlarged: {sticker}"
        );
    }

    #[test]
    fn very_short_gif_frames_are_spread_like_in_browsers() {
        let first = ATTEMPTS[0];
        let normal = filter(ImageKind::Emote, first, true, false);
        assert!(
            normal.starts_with(&format!("fps={},", first.fps)),
            "{normal}"
        );
        let retimed = filter(ImageKind::Emote, first, true, true);
        assert!(retimed.starts_with("setpts=N/(10*TB),fps=10,"), "{retimed}");
        assert!(!filter(ImageKind::Emote, first, false, true).contains("fps"));
    }

    #[test]
    fn headers_are_read_correctly() {
        assert_eq!(
            inspect(&png(112, 64)).map(|i| (i.width, i.height, i.animated)),
            Some((112, 64, false))
        );
        let still = inspect(&gif(1)).unwrap();
        assert_eq!((still.width, still.height, still.animated), (2, 3, false));
        assert!(inspect(&gif(2)).unwrap().animated);
    }

    #[test]
    fn prepared_files_must_meet_the_limits() {
        assert!(check_prepared(&png(112, 112), ImageKind::Emote).is_ok());
        assert!(
            check_prepared(&png(3840, 2160), ImageKind::Emote)
                .unwrap_err()
                .contains("112")
        );
        let mut large = png(64, 64);
        large.resize(ImageKind::Emote.limits().static_bytes + 1, 0);
        assert!(
            check_prepared(&large, ImageKind::Emote)
                .unwrap_err()
                .contains("завеликий")
        );
        assert!(check_prepared(b"<svg></svg>", ImageKind::Emote).is_err());
    }

    #[test]
    fn damaged_files_do_not_panic() {
        for length in 0..40 {
            let bytes = gif(2);
            let _ = inspect(&bytes[..length.min(bytes.len())]);
            let image = png(1, 1);
            let _ = inspect(&image[..length.min(image.len())]);
        }
        let _ = inspect(b"RIFF\0\0\0\0WEBPVP8X");
    }

    #[tokio::test]
    async fn a_huge_animation_becomes_a_small_emoji() {
        if std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "syrnyk-img-{}",
            crate::crypto::random_id().unwrap()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (source, target) = (dir.join("in.gif"), dir.join("out.webp"));
        let made = std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=1440x1440:r=15:d=3",
                "-y",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(made.success());
        let original = std::fs::metadata(&source).unwrap().len();
        optimize("ffmpeg", &source, &target, ImageKind::Emote)
            .await
            .unwrap();
        let output = std::fs::read(&target).unwrap();
        let info = inspect(&output).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(info.mime, "image/webp");
        assert!(info.animated);
        assert!(info.width <= 112 && info.height <= 112, "{info:?}");
        assert!(
            output.len() <= ImageKind::Emote.limits().animated_bytes,
            "{} of {original}",
            output.len()
        );
    }
}
