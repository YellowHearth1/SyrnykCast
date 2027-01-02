//! «Кадр етеру»: one picture of the running broadcast at `/frame.jpg`, for the card a messenger
//! shows under a link to the site and for the list of streamers. FFmpeg decodes a single keyframe
//! of the clip buffer, and only when somebody asks: at most once a minute, whoever asks, and never
//! while nobody does.

use crate::app::App;
use crate::aside;
use axum::body::Bytes;
use std::process::Stdio;
use std::time::{Duration, Instant};
use syrnyk_media::clip_buffer::KeyPicture;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// How long one picture serves everyone.
pub const FRESH: Duration = Duration::from_secs(60);
/// Decoding one picture takes a fraction of a second.
const TIMEOUT: Duration = Duration::from_secs(10);
/// A JPEG of this width is far smaller.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The last picture made; `None` inside says that the last try failed.
#[derive(Default)]
pub struct FrameCache(tokio::sync::Mutex<Option<Kept>>);

struct Kept {
    /// Which broadcast it is of.
    broadcast: u64,
    made: Instant,
    picture: Option<Bytes>,
}

/// Whether anyone may see a picture of the broadcast that is on now: the streamer allows it, the
/// stream is open to everyone, it is no rehearsal, and no film for the site's viewers alone is on.
pub fn allowed(app: &App) -> bool {
    let site = app.site();
    site.live_frame
        && !site.members_only_stream
        && !app.rehearsal.is_on()
        && app.media.status().borrow().live
}

/// A picture of the broadcast, not older than a minute and one distance between keyframes. `None`
/// when there is nothing to show or it is not for everyone.
pub async fn current(app: &App) -> Option<Bytes> {
    if !allowed(app) || crate::cinema::film_mode(app).await.unwrap_or(true) {
        return None;
    }
    // One FFmpeg at a time: the others wait here and take its picture.
    let mut kept = app.live_frame.0.lock().await;
    let source = crate::recordings::newest_picture(app)?;
    if let Some(last) = kept
        .as_ref()
        .filter(|last| last.broadcast == source.broadcast && last.made.elapsed() < FRESH)
    {
        return last.picture.clone();
    }
    let broadcast = source.broadcast;
    let picture = match decode(&app.config.media.ffmpeg, source).await {
        Ok(picture) => Some(picture),
        Err(error) => {
            tracing::debug!(%error, "no picture of the broadcast");
            None
        }
    };
    *kept = Some(Kept {
        broadcast,
        made: Instant::now(),
        picture: picture.clone(),
    });
    picture
}

/// Turns the first picture of a piece into a JPEG at most 1280 pixels wide.
async fn decode(ffmpeg: &str, source: KeyPicture) -> std::io::Result<Bytes> {
    let mut command = aside::command(ffmpeg, aside::LATER);
    command
        .args(["-hide_banner", "-loglevel", "error"])
        .args(["-threads", "1", "-f", "mp4", "-i", "pipe:0"])
        .args(["-an", "-frames:v", "1", "-vf", "scale='min(1280,iw)':-2"])
        .args(["-c:v", "mjpeg", "-pix_fmt", "yuvj420p", "-q:v", "5"])
        .args(["-f", "mjpeg", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = aside::spawn(&mut command, aside::LATER)?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let work = async {
        let feed = async {
            if let Some(mut stdin) = stdin {
                for part in source.chunks {
                    // FFmpeg closes its end as soon as it has the picture.
                    if stdin.write_all(&part).await.is_err() {
                        break;
                    }
                }
            }
        };
        let read = async {
            let mut picture = Vec::new();
            if let Some(stdout) = stdout {
                stdout.take(MAX_BYTES).read_to_end(&mut picture).await?;
            }
            Ok::<_, std::io::Error>(picture)
        };
        let ((), picture) = tokio::join!(feed, read);
        child.wait().await?;
        picture
    };
    let picture = tokio::time::timeout(TIMEOUT, work)
        .await
        .map_err(|_| std::io::Error::other("FFmpeg took too long"))??;
    // A whole JPEG begins and ends with its markers.
    if picture.starts_with(&[0xff, 0xd8]) && picture.ends_with(&[0xff, 0xd9]) {
        Ok(picture.into())
    } else {
        Err(std::io::Error::other("FFmpeg gave no picture"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn picture(chunks: [Vec<u8>; 2]) -> KeyPicture {
        KeyPicture {
            chunks: chunks.map(Arc::from),
            broadcast: 1,
        }
    }

    #[tokio::test]
    async fn one_piece_of_the_buffer_becomes_a_small_jpeg() {
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=1920x1080:rate=10:duration=1",
            ])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .args(["-movflags", "+frag_keyframe+empty_moov+default_base_moof"])
            .args(["-f", "mp4", "pipe:1"])
            .output();
        let Ok(made) = made.map(|output| output.stdout) else {
            return;
        };
        let Some(split) = made.windows(4).position(|name| name == b"moof") else {
            return;
        };
        let (init, piece) = made.split_at(split - 4);
        let jpeg = decode("ffmpeg", picture([init.to_vec(), piece.to_vec()]))
            .await
            .unwrap();
        assert!(jpeg.len() > 5_000 && jpeg.len() < 500_000, "{}", jpeg.len());
        // The size stands in the frame header: 1280 pixels wide, 720 high.
        let size = [0x02, 0xd0, 0x05, 0x00];
        assert!(jpeg.windows(4).any(|bytes| bytes == size));
        let broken = decode("ffmpeg", picture([vec![1; 100], vec![2; 100]])).await;
        assert!(broken.is_err());
    }
}
