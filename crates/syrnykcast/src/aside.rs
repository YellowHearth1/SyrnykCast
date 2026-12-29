//! Work that may wait: it must not take the processor from the broadcast (В-689).
//!
//! The server, OBS and the game often share one old computer. Whatever the server does besides
//! relaying — a picture somebody uploaded, a frame for the link card, a check of a sticker — runs at
//! a lower priority, so while the processor is busy the video and the chat go first, and when it is
//! not, the work takes as long as it always did.

use std::ffi::OsStr;
use std::path::Path;
use tokio::process::Command;

/// Pictures, sounds and checks that somebody waits for: about a tenth of a busy core.
pub const LATER: u8 = 10;
/// Clips and stills of recordings: only what nobody else needs.
pub const LAST: u8 = 19;
/// Words read aloud on the stream: they must come soon, but the picture is still first.
pub const SOON: u8 = 5;

/// A program to run at a lower priority. It starts as usual where the system has no `nice`, and where
/// the program itself is missing, so that the mistake stays «not found» and not an exit code.
#[must_use]
pub fn command(program: impl AsRef<OsStr>, priority: u8) -> Command {
    let program = program.as_ref();
    match syrnyk_media::clip::low_priority() {
        Some(nice) if installed(program) => {
            let mut command = Command::new(nice);
            command.arg("-n").arg(priority.to_string()).arg(program);
            command
        }
        _ => Command::new(program),
    }
}

fn installed(program: &OsStr) -> bool {
    let program = Path::new(program);
    // Like the system itself: only a bare name is looked for in the folders of programs.
    if program.components().count() > 1 {
        return program.is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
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
