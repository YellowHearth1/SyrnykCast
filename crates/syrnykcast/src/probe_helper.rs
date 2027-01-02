//! Separate process that tests video encoders.
//!
//! GPU drivers need broad access to `/proc` and `/sys`, which the internet-facing server must not
//! have. So a small helper is started before the server isolates itself. It accepts only a few
//! fixed requests over a private pipe and cannot read personal files either.
//!
//! Every request carries a number and its answer the same one, so an answer that comes after the
//! server stopped waiting is dropped and never taken for the answer to the next request.

use crate::images::{ImageKind, optimize};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use syrnyk_media::gives_way;
use syrnyk_media::probe::{benchmark, detect_hardware, is_known_encoder, measure_speed};
use syrnyk_media::transcode::GIVES_WAY;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, oneshot};
use tokio::time::timeout;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
/// The longest one uploaded file is worked on, all attempts together: less than
/// [`REQUEST_TIMEOUT`], so the person hears why, and the helper is free for the next file.
const FILE_LIMIT: Duration = Duration::from_secs(85);

/// One request on the pipe.
#[derive(Serialize, Deserialize)]
struct Asked {
    id: u64,
    request: ProbeRequest,
}

/// Its answer.
#[derive(Serialize, Deserialize)]
struct Answered {
    id: u64,
    answer: Value,
}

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
    /// Whether the system shares the processor between sessions first (requirement В-689). The
    /// isolated server cannot see it.
    SessionsCompete,
    /// Lower the session of a program that the server has started.
    GiveWay {
        /// The number of its process.
        pid: u32,
        /// How far, as for `nice`.
        priority: u8,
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
    /// The layers of a running broadcast start and stop at once, and giving way costs nothing;
    /// everything else loads the computer and is done one after another.
    const fn waits_its_turn(&self) -> bool {
        !matches!(
            self,
            Self::TranscodeStart { .. }
                | Self::TranscodeStop { .. }
                | Self::SessionsCompete
                | Self::GiveWay { .. }
        )
    }

    /// The request works on a file somebody uploaded.
    const fn is_upload(&self) -> bool {
        matches!(
            self,
            Self::Optimize { .. } | Self::Frames { .. } | Self::CleanSound { .. }
        )
    }

    /// Refuses anything that could turn into unexpected command-line arguments.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Detect | Self::TranscodeStop { .. } | Self::SessionsCompete => true,
            // Only lower than usual, and never another user's or the system's process.
            Self::GiveWay { pid, priority } => *pid > 1 && (1..=19).contains(priority),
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
                    if job.gives_way() {
                        crate::aside::started(process.id(), GIVES_WAY);
                    }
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
        ProbeRequest::SessionsCompete => json!(gives_way::sessions_compete()),
        ProbeRequest::GiveWay { pid, priority } => {
            // The helper is a child of the server, and so is the program.
            let server = std::os::unix::process::parent_id();
            json!(gives_way::lower(pid, server, priority).await)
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

/// [`answer`] within [`FILE_LIMIT`] for uploaded files; FFmpeg stops with it.
async fn answer_in_time(request: ProbeRequest, ffmpeg: &str, data_dir: &Path) -> Value {
    if !request.is_upload() {
        return answer(request, ffmpeg, data_dir).await;
    }
    timeout(FILE_LIMIT, answer(request, ffmpeg, data_dir))
        .await
        .unwrap_or_else(|_| json!({ "error": "Файл обробляється занадто довго." }))
}

/// Serves requests from standard input until the server closes it.
///
/// # Errors
/// Fails when isolation or standard input fails.
pub fn run(ffmpeg: &str, data_dir: &Path) -> Result<(), String> {
    crate::sandbox::restrict_probe(data_dir).map_err(|error| error.to_string())?;
    crate::aside::lower_sessions_here();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let ffmpeg: Arc<str> = ffmpeg.into();
    let data_dir: Arc<PathBuf> = Arc::new(data_dir.to_owned());
    runtime.block_on(async {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        let output = Arc::new(Mutex::new(tokio::io::stdout()));
        let turn = Arc::new(Mutex::new(()));
        while let Some(line) = lines.next_line().await.map_err(|error| error.to_string())? {
            let Ok(Asked { id, request }) = serde_json::from_str(&line) else {
                continue;
            };
            let (ffmpeg, data_dir) = (Arc::clone(&ffmpeg), Arc::clone(&data_dir));
            let (output, turn) = (Arc::clone(&output), Arc::clone(&turn));
            tokio::spawn(async move {
                let _turn = if request.waits_its_turn() {
                    Some(turn.lock().await)
                } else {
                    None
                };
                let answer = answer_in_time(request, &ffmpeg, &data_dir).await;
                let line = json!(Answered { id, answer });
                let mut output = output.lock().await;
                // A closed pipe means the server is gone, and the loop above ends too.
                let _ = output.write_all(format!("{line}\n").as_bytes()).await;
                let _ = output.flush().await;
            });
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

/// Requests whose answers have not come yet; `None` once the helper is gone.
type Waiting = Arc<std::sync::Mutex<Option<HashMap<u64, oneshot::Sender<Value>>>>>;

/// Connection from the server to its helper.
pub struct ProbeClient {
    input: Mutex<tokio::process::ChildStdin>,
    waiting: Waiting,
    next: AtomicU64,
    /// Held by a request that loads the computer, so its time limit starts when its turn comes.
    turn: Mutex<()>,
    /// Kept so the helper stays a child of the server for its whole life.
    _child: Child,
}

/// Gives each answer to the request that asked for it.
async fn give_answers(output: tokio::process::ChildStdout, waiting: Waiting) {
    let mut lines = BufReader::new(output).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(Answered { id, answer }) = serde_json::from_str(&line) else {
            continue;
        };
        let asked = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
            .and_then(|waiting| waiting.remove(&id));
        // Nobody waits for an answer that came too late.
        if let Some(asked) = asked {
            let _ = asked.send(answer);
        }
    }
    // The helper is gone: everyone who waits hears it at once.
    waiting
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
}

impl ProbeClient {
    /// Connects the pipes to the async runtime.
    ///
    /// # Errors
    /// Fails when the pipes cannot be registered.
    pub fn connect(pipes: HelperPipes) -> io::Result<Self> {
        let input = tokio::process::ChildStdin::from_std(pipes.input)?;
        let output = tokio::process::ChildStdout::from_std(pipes.output)?;
        let waiting: Waiting = Arc::new(std::sync::Mutex::new(Some(HashMap::new())));
        tokio::spawn(give_answers(output, Arc::clone(&waiting)));
        Ok(Self {
            input: Mutex::new(input),
            waiting,
            next: AtomicU64::new(1),
            turn: Mutex::new(()),
            _child: pipes.child,
        })
    }

    /// Sends one request and waits for its answer.
    pub async fn request(&self, request: &ProbeRequest) -> Option<Value> {
        let _turn = if request.waits_its_turn() {
            Some(self.turn.lock().await)
        } else {
            None
        };
        self.ask(request, REQUEST_TIMEOUT).await
    }

    async fn ask(&self, request: &ProbeRequest, wait: Duration) -> Option<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let line = format!("{}\n", json!({ "id": id, "request": request }));
        let (asked, answer) = oneshot::channel();
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()?
            .insert(id, asked);
        let answer = timeout(wait, async {
            {
                let mut input = self.input.lock().await;
                input.write_all(line.as_bytes()).await.ok()?;
                input.flush().await.ok()?;
            }
            answer.await.ok()
        })
        .await;
        if answer.is_err()
            && let Some(waiting) = self
                .waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
        {
            waiting.remove(&id);
        }
        answer.ok()?.filter(|value| !value.is_null())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A helper played by a shell script: it answers the first request after a second.
    fn slow_helper() -> HelperPipes {
        let script = r#"
            while read -r line; do
              id=${line#*'"id":'}; id=${id%%[,\}]*}
              [ "$id" = 1 ] && sleep 1
              printf '{"id":%s,"answer":{"for":%s}}\n' "$id" "$id"
            done"#;
        let mut child = Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        HelperPipes {
            input: child.stdin.take().unwrap(),
            output: child.stdout.take().unwrap(),
            child,
        }
    }

    #[tokio::test]
    async fn an_answer_that_comes_too_late_is_not_taken_for_the_next_one() {
        let client = ProbeClient::connect(slow_helper()).unwrap();
        let ask = |wait| client.ask(&ProbeRequest::Detect, Duration::from_millis(wait));
        assert_eq!(ask(100).await, None);
        assert_eq!(ask(5_000).await, Some(json!({ "for": 2 })));
        assert_eq!(ask(5_000).await, Some(json!({ "for": 3 })));
    }

    #[tokio::test]
    async fn a_request_the_person_gave_up_does_not_shift_the_answers() {
        let client = ProbeClient::connect(slow_helper()).unwrap();
        // A closed page drops the request while the helper still works on it.
        let gone = timeout(
            Duration::from_millis(100),
            client.request(&ProbeRequest::Detect),
        );
        assert!(gone.await.is_err());
        let next = client.request(&ProbeRequest::Detect).await;
        assert_eq!(next, Some(json!({ "for": 2 })));
    }

    #[tokio::test]
    async fn a_helper_that_is_gone_answers_nobody_and_keeps_nobody_waiting() {
        let mut child = Command::new("true")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let client = ProbeClient::connect(HelperPipes {
            input: child.stdin.take().unwrap(),
            output: child.stdout.take().unwrap(),
            child,
        })
        .unwrap();
        let answer = timeout(
            Duration::from_secs(5),
            client.request(&ProbeRequest::Detect),
        );
        assert_eq!(answer.await.unwrap(), None);
    }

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
