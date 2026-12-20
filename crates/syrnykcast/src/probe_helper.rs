//! Separate process that tests video encoders.
//!
//! GPU drivers need broad access to `/proc` and `/sys`, which the internet-facing server must not
//! have. So a small helper is started before the server isolates itself. It accepts only two
//! fixed requests over a private pipe and cannot read personal files either.

use crate::images::{ImageKind, optimize};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::PoisonError;
use std::time::Duration;
use syrnyk_media::probe::{benchmark, detect_hardware, is_known_encoder, measure_speed};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;
use tokio::time::timeout;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

/// What the server may ask for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ProbeRequest {
    /// Find hardware and test encoders.
    Detect,
    /// Measure several encoders running together.
    Benchmark {
        /// Encoder name.
        encoder: String,
        /// Picture width.
        width: u32,
        /// Picture height.
        height: u32,
        /// Frames per second.
        fps: u32,
        /// Parallel encoders.
        sessions: u32,
    },
    /// How fast one encoder makes pictures of this size, not paced (requirement В-507).
    Speed {
        /// Encoder name.
        encoder: String,
        /// Picture width.
        width: u32,
        /// Picture height.
        height: u32,
        /// Frames per second.
        fps: u32,
    },
    /// Compress an uploaded picture.
    Optimize {
        /// What the picture is for.
        kind: ImageKind,
        /// Random upload name inside the uploads folder.
        name: String,
    },
    /// Rebuild an uploaded sound without covers, tags or tail (requirement В-713).
    CleanSound {
        /// What the upload is, from its first bytes.
        format: crate::sound_clean::SoundFormat,
        /// Random upload name inside the uploads folder.
        name: String,
    },
    /// Prepare an uploaded picture's frames for the nudity filter.
    Frames {
        /// Random upload name inside the uploads folder.
        name: String,
    },
    /// Start FFmpeg making lighter layers of the broadcast (requirement В-482). Only the helper
    /// can reach the graphics card, so it runs FFmpeg; the pipes are in the data folder.
    TranscodeStart {
        /// What FFmpeg makes.
        job: syrnyk_media::transcode::TranscodeJob,
    },
    /// Stop that FFmpeg, if it is still the one of this run.
    TranscodeStop {
        /// Run number of the job to stop.
        run: u64,
    },
}

/// Folder for pictures being processed.
#[must_use]
pub fn uploads_dir(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("uploads")
}

fn is_upload_name(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl ProbeRequest {
    /// Refuses anything that could turn into unexpected command-line arguments.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Detect | Self::TranscodeStop { .. } => true,
            Self::TranscodeStart { job } => job.is_valid(),
            Self::Optimize { name, .. } | Self::Frames { name } | Self::CleanSound { name, .. } => {
                is_upload_name(name)
            }
            Self::Speed {
                encoder,
                width,
                height,
                fps,
            } => {
                is_known_encoder(encoder)
                    && (160..=3840).contains(width)
                    && (90..=2160).contains(height)
                    && (1..=120).contains(fps)
            }
            Self::Benchmark {
                encoder,
                width,
                height,
                fps,
                sessions,
            } => {
                is_known_encoder(encoder)
                    && (160..=3840).contains(width)
                    && (90..=2160).contains(height)
                    && (1..=120).contains(fps)
                    && (1..=8).contains(sessions)
            }
        }
    }
}

/// The helper's running transcoder FFmpeg with its run number; dropping it stops FFmpeg.
static TRANSCODER: std::sync::Mutex<Option<(u64, syrnyk_media::transcode::FfmpegProcess)>> =
    std::sync::Mutex::new(None);

async fn answer(request: ProbeRequest, ffmpeg: &str, data_dir: &Path) -> Value {
    if !request.is_valid() {
        return Value::Null;
    }
    match request {
        ProbeRequest::Detect => {
            serde_json::to_value(detect_hardware(ffmpeg).await).unwrap_or_default()
        }
        ProbeRequest::Benchmark {
            encoder,
            width,
            height,
            fps,
            sessions,
        } => serde_json::to_value(benchmark(ffmpeg, &encoder, width, height, fps, sessions).await)
            .unwrap_or_default(),
        ProbeRequest::Speed {
            encoder,
            width,
            height,
            fps,
        } => json!({ "speed": measure_speed(ffmpeg, &encoder, width, height, fps).await }),
        ProbeRequest::Optimize { kind, name } => {
            let folder = uploads_dir(data_dir);
            let result = optimize(
                ffmpeg,
                &folder.join(format!("{name}.src")),
                &folder.join(format!("{name}.webp")),
                kind,
            )
            .await;
            match result {
                Ok(()) => json!({ "ok": true }),
                Err(message) => json!({ "error": message }),
            }
        }
        ProbeRequest::TranscodeStart { job } => {
            let base = crate::transcoding::transcode_dir(data_dir);
            match syrnyk_media::transcode::FfmpegProcess::start(ffmpeg, &base, &job) {
                Ok(process) => {
                    *TRANSCODER.lock().unwrap_or_else(PoisonError::into_inner) =
                        Some((job.run, process));
                    json!({ "ok": true })
                }
                Err(message) => json!({ "error": message }),
            }
        }
        ProbeRequest::TranscodeStop { run } => {
            let mut running = TRANSCODER.lock().unwrap_or_else(PoisonError::into_inner);
            if running.as_ref().is_some_and(|(current, _)| *current == run) {
                running.take();
            }
            json!({ "ok": true })
        }
        ProbeRequest::CleanSound { format, name } => {
            let folder = uploads_dir(data_dir);
            let result = crate::sound_clean::clean_sound(
                ffmpeg,
                format,
                &folder.join(format!("{name}.src")),
                &folder.join(format!("{name}.ogg")),
            )
            .await;
            match result {
                Ok(()) => json!({ "ok": true }),
                Err(message) => json!({ "error": message }),
            }
        }
        ProbeRequest::Frames { name } => {
            let folder = uploads_dir(data_dir);
            let result = crate::images::frames_for_check(
                ffmpeg,
                &folder.join(format!("{name}.src")),
                &folder.join(format!("{name}.rgb")),
            )
            .await;
            match result {
                Ok(()) => json!({ "ok": true }),
                Err(message) => json!({ "error": message }),
            }
        }
    }
}

/// Serves requests from standard input until the server closes it.
///
/// # Errors
/// Fails when isolation or standard input fails.
pub fn run(ffmpeg: &str, data_dir: &Path) -> Result<(), String> {
    crate::sandbox::restrict_probe(data_dir).map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime.block_on(async {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        let mut output = tokio::io::stdout();
        while let Some(line) = lines.next_line().await.map_err(|error| error.to_string())? {
            let result = match serde_json::from_str::<ProbeRequest>(&line) {
                Ok(request) => answer(request, ffmpeg, data_dir).await,
                Err(_) => Value::Null,
            };
            output
                .write_all(format!("{result}\n").as_bytes())
                .await
                .map_err(|error| error.to_string())?;
            output.flush().await.map_err(|error| error.to_string())?;
        }
        Ok(())
    })
}

/// Pipes of a started helper, before the async runtime exists.
pub struct HelperPipes {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
}

/// Starts the helper. Call this before the server isolates itself.
///
/// # Errors
/// Fails when the program cannot be started.
pub fn spawn(config_path: &Path, from_env: bool) -> io::Result<HelperPipes> {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("probe-helper");
    if from_env {
        command.arg("--env");
    } else {
        command.arg("--config").arg(config_path);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let input = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no helper input"))?;
    let output = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no helper output"))?;
    Ok(HelperPipes {
        child,
        input,
        output,
    })
}

type Pipes = (
    tokio::process::ChildStdin,
    tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
);

/// Connection from the server to its helper.
pub struct ProbeClient {
    pipes: Mutex<Pipes>,
    /// Kept so the helper stays a child of the server for its whole life.
    _child: Child,
}

impl ProbeClient {
    /// Connects the pipes to the async runtime.
    ///
    /// # Errors
    /// Fails when the pipes cannot be registered.
    pub fn connect(pipes: HelperPipes) -> io::Result<Self> {
        let input = tokio::process::ChildStdin::from_std(pipes.input)?;
        let output = tokio::process::ChildStdout::from_std(pipes.output)?;
        Ok(Self {
            pipes: Mutex::new((input, BufReader::new(output).lines())),
            _child: pipes.child,
        })
    }

    /// Sends one request and waits for its answer.
    pub async fn request(&self, request: &ProbeRequest) -> Option<Value> {
        let line = format!("{}\n", serde_json::to_string(request).ok()?);
        let mut pipes = self.pipes.lock().await;
        pipes.0.write_all(line.as_bytes()).await.ok()?;
        pipes.0.flush().await.ok()?;
        let answer = timeout(REQUEST_TIMEOUT, pipes.1.next_line())
            .await
            .ok()?
            .ok()??;
        serde_json::from_str(&answer)
            .ok()
            .filter(|value: &Value| !value.is_null())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_measurements_accept_only_known_encoders_and_sane_sizes() {
        let speed = |encoder: &str, width| ProbeRequest::Speed {
            encoder: encoder.into(),
            width,
            height: 1080,
            fps: 60,
        };
        assert!(speed("libvpx-vp9", 1920).is_valid());
        assert!(!speed("-i /home/x", 1920).is_valid());
        assert!(!speed("h264_nvenc", 99_999).is_valid());
    }

    #[test]
    fn only_known_encoders_and_sane_sizes_pass() {
        let good = ProbeRequest::Benchmark {
            encoder: "h264_nvenc".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            sessions: 3,
        };
        assert!(good.is_valid());
        let hostile = ProbeRequest::Benchmark {
            encoder: "-i /home/x".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            sessions: 3,
        };
        assert!(!hostile.is_valid());
        let huge = ProbeRequest::Benchmark {
            encoder: "libx264".into(),
            width: 99_999,
            height: 1080,
            fps: 60,
            sessions: 3,
        };
        assert!(!huge.is_valid());
        assert!(
            !ProbeRequest::Optimize {
                kind: ImageKind::Emote,
                name: "../../secret".into()
            }
            .is_valid()
        );
        assert!(
            ProbeRequest::Optimize {
                kind: ImageKind::Emote,
                name: "a".repeat(32)
            }
            .is_valid()
        );
        let sound = |name: &str| ProbeRequest::CleanSound {
            format: crate::sound_clean::SoundFormat::Mp3,
            name: name.into(),
        };
        assert!(sound(&"b".repeat(32)).is_valid());
        assert!(!sound("../../etc/passwd").is_valid());
        assert!(!sound("-i http://example.com/x").is_valid());
    }
}
