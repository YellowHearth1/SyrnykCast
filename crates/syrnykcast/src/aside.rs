//! Work that may wait: it must not take the processor from the broadcast (В-689).
//!
//! The server, OBS and the game often share one old computer. Whatever the server does besides
//! relaying — a picture somebody uploaded, a frame for the link card, a check of a sticker — runs at
//! a lower priority, so while the processor is busy the video and the chat go first, and when it is
//! not, the work takes as long as it always did.

use crate::probe_helper::{ProbeClient, ProbeRequest};
use std::ffi::OsStr;
use std::process::ExitStatus;
use std::sync::{Arc, OnceLock};
use syrnyk_media::gives_way;
use tokio::process::{Child, Command};

/// Pictures, sounds and checks that somebody waits for: about a tenth of a busy core.
pub const LATER: u8 = 10;
/// Clips and stills of recordings: only what nobody else needs.
pub const LAST: u8 = 19;
/// Words read aloud on the stream: they must come soon, but the picture is still first.
pub const SOON: u8 = 5;

/// Who lowers the sessions of this process's programs, where sessions compete for the processor.
static SESSIONS: OnceLock<Sessions> = OnceLock::new();

enum Sessions {
    /// This process does it itself.
    Here,
    /// The isolated server cannot, so its helper does it.
    Helper(Arc<ProbeClient>),
}

/// The helper lowers the sessions of its programs itself.
pub fn lower_sessions_here() {
    if gives_way::sessions_compete() && SESSIONS.set(Sessions::Here).is_ok() {
        gives_way::use_own_sessions();
    }
}

/// The isolated server asks its helper to lower the sessions of its programs.
pub async fn lower_sessions_through(helper: &Arc<ProbeClient>) {
    // The server cannot see the switch of the system, so the helper answers for it.
    let compete = helper.request(&ProbeRequest::SessionsCompete).await;
    if compete.is_some_and(|answer| answer == true)
        && SESSIONS.set(Sessions::Helper(Arc::clone(helper))).is_ok()
    {
        gives_way::use_own_sessions();
    }
}

/// A program to run at a lower priority; start it with [`spawn`] or [`run`].
#[must_use]
pub fn command(program: impl AsRef<OsStr>, priority: u8) -> Command {
    gives_way::command(program, priority).into()
}

/// Starts a program made with [`command`] and lowers its session where that matters.
///
/// # Errors
/// Fails when the program does not start.
pub fn spawn(command: &mut Command, priority: u8) -> std::io::Result<Child> {
    let child = command.spawn()?;
    if let Some(pid) = child.id() {
        started(pid, priority);
    }
    Ok(child)
}

/// Like [`spawn`], and waits until the program ends.
///
/// # Errors
/// Fails when the program does not start.
pub async fn run(command: &mut Command, priority: u8) -> std::io::Result<ExitStatus> {
    spawn(command, priority)?.wait().await
}

/// Lowers the session of a program that has just started, in the background: nobody waits for it.
pub fn started(pid: u32, priority: u8) {
    let Some(sessions) = SESSIONS.get() else {
        return;
    };
    tokio::spawn(async move {
        let lowered = match sessions {
            Sessions::Here => gives_way::lower(pid, std::process::id(), priority).await,
            Sessions::Helper(helper) => helper
                .request(&ProbeRequest::GiveWay { pid, priority })
                .await
                .is_some_and(|answer| answer == true),
        };
        if !lowered {
            tracing::debug!(pid, "the session of a program stayed as it was");
        }
    });
}

/// Runs a long computation on a thread of its own at a lower priority. The threads of the runtime
/// are shared, and a priority once lowered cannot be raised again. `None` when it failed.
pub async fn thread<T, F>(work: F) -> Option<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let (done, answer) = tokio::sync::oneshot::channel();
    let work = crate::one_request::carried(move || {
        #[cfg(target_os = "linux")]
        if let Err(error) = rustix::process::nice(i32::from(LATER)) {
            tracing::debug!(%error, "the priority of a computation stayed as it was");
        }
        let _ = done.send(work());
    });
    std::thread::Builder::new()
        .name("aside".into())
        .spawn(work)
        .ok()?;
    answer.await.ok()
}

#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn priority() -> i32 {
        rustix::process::getpriority_process(None).unwrap()
    }

    #[tokio::test]
    async fn a_program_runs_at_the_priority_it_was_given() {
        // `nice` without a command prints its own priority.
        for step in [SOON, LATER] {
            let output = command("nice", step).output().await.unwrap();
            let printed: i32 = String::from_utf8(output.stdout)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            assert_eq!(printed, (priority() + i32::from(step)).min(19));
        }
    }

    #[tokio::test]
    async fn a_missing_program_is_still_not_found() {
        for program in ["syrnyk-no-such-program", "/nowhere/ffmpeg"] {
            let error = command(program, LATER).status().await.unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::NotFound, "{program}");
        }
    }

    #[tokio::test]
    async fn a_computation_gives_way_and_leaves_the_others_alone() {
        let before = priority();
        let inside = thread(priority).await.unwrap();
        assert_eq!(inside, (before + i32::from(LATER)).min(19));
        assert_eq!(priority(), before);
    }
}
