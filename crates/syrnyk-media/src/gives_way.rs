//! Programs that give way to the broadcast, OBS and the game on the same computer (В-689, В-706).
//!
//! A lower priority (`nice`) is enough when everything runs in one group of the scheduler. Many
//! desktop kernels put every session into a group of its own (`autogroup`) and share the processor
//! between the groups first, so there a program of the server at the lowest priority still takes as
//! much as OBS or the game, which were started in another session. Such a program therefore gets a
//! session of its own, and the whole session gets the lower priority.

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const SWITCH: &str = "/proc/sys/kernel/sched_autogroup_enabled";
/// How long a just started program may take to open its session.
const TRIES: u32 = 40;
/// The kernel lets an ordinary user lower one session in a tenth of a second.
const PAUSE: Duration = Duration::from_millis(50);

/// Programs start in sessions of their own, because somebody will lower those.
static OWN_SESSIONS: AtomicBool = AtomicBool::new(false);

fn tool(name: &str) -> Option<PathBuf> {
    ["/usr/bin", "/bin"]
        .iter()
        .map(|folder| Path::new(folder).join(name))
        .find(|path| path.is_file())
}

/// Whether this system has `nice`.
#[must_use]
pub fn available() -> bool {
    tool("nice").is_some()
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

/// A program to run at a lower priority. It starts as usual where the system has no `nice`, and where
/// the program itself is missing, so that the mistake stays «not found» and not an exit code.
///
/// Once it runs, its session is to be lowered too: see [`lower`].
#[must_use]
pub fn command(program: impl AsRef<OsStr>, priority: u8) -> Command {
    let program = program.as_ref();
    let Some(nice) = tool("nice").filter(|_| installed(program)) else {
        return Command::new(program);
    };
    // Without somebody to lower it, a session of its own would only take more from the others.
    let session = tool("setsid").filter(|_| OWN_SESSIONS.load(Ordering::Relaxed));
    let mut command = match session {
        Some(session) => {
            let mut command = Command::new(session);
            command.arg(nice);
            command
        }
        None => Command::new(nice),
    };
    command.arg("-n").arg(priority.to_string()).arg(program);
    command
}

/// Whether the processor is shared between sessions before it is shared between programs. Read
/// before the server isolates itself: afterwards it cannot see this file.
#[must_use]
pub fn sessions_compete() -> bool {
    std::fs::read_to_string(SWITCH).is_ok_and(|switch| switch.trim() == "1")
}

/// From now on [`command`] starts programs in sessions of their own, and [`lower`] follows.
pub fn use_own_sessions() {
    OWN_SESSIONS.store(true, Ordering::Relaxed);
}

/// Whether the session of a program started with [`command`] has to be lowered.
#[must_use]
pub fn own_sessions() -> bool {
    OWN_SESSIONS.load(Ordering::Relaxed)
}

/// The name of a process's group: `/autogroup-12 nice 0` has `/autogroup-12`.
fn group(process: &str) -> Option<String> {
    let text = std::fs::read_to_string(format!("/proc/{process}/autogroup")).ok()?;
    text.split_whitespace().next().map(str::to_owned)
}

/// Whether `stat` of a process says that `parent` started it and that it leads its own session.
fn leads_its_session(stat: &str, pid: u32, parent: u32) -> bool {
    // The name of the program stands in brackets and may hold spaces and brackets itself.
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return false;
    };
    let mut fields = rest.split_whitespace().skip(1).map(str::parse);
    let (started_by, _, session) = (fields.next(), fields.next(), fields.next());
    started_by == Some(Ok(parent)) && session == Some(Ok(pid))
}

/// One try to lower the session of a program. `None` when it is too early or the kernel asks to wait.
fn try_to_lower(pid: u32, parent: u32, priority: u8) -> Option<bool> {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return Some(false);
    };
    let (own, its) = (group("self")?, group(&pid.to_string())?);
    if own == its || !leads_its_session(&stat, pid, parent) {
        return None;
    }
    let path = format!("/proc/{pid}/autogroup");
    let Ok(mut file) = std::fs::OpenOptions::new().write(true).open(path) else {
        return Some(false);
    };
    match file.write_all(priority.to_string().as_bytes()) {
        Ok(()) => Some(true),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => None,
        Err(_) => Some(false),
    }
}

/// Lowers the whole session of a program that `parent` started with [`command`]. Only such a program
/// is touched, never another one that got the same number later. Returns whether it worked; a
/// program that has already finished does not need it.
pub async fn lower(pid: u32, parent: u32, priority: u8) -> bool {
    for _ in 0..TRIES {
        if let Some(done) = try_to_lower(pid, parent, priority.min(19)) {
            return done;
        }
        tokio::time::sleep(PAUSE).await;
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_a_child_that_leads_its_session_is_lowered() {
        let stat = "42 (a (strange) name) S 7 42 42 0 -1 4194560 100";
        assert!(leads_its_session(stat, 42, 7));
        assert!(!leads_its_session(stat, 42, 8), "another parent");
        assert!(!leads_its_session(stat, 43, 7), "another session");
        assert!(!leads_its_session("42 (cut off", 42, 7));
        assert!(!leads_its_session("42 (cut) S 7", 42, 7));
    }

    #[test]
    fn a_program_that_shares_the_session_stays_as_it_is() {
        // Like every program of a server that runs without a helper.
        let mut child = Command::new("sleep").arg("5").spawn().unwrap();
        let own = std::process::id();
        assert_ne!(try_to_lower(child.id(), own, 19), Some(true));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(try_to_lower(child.id(), own, 19), Some(false), "it is gone");
    }

    #[tokio::test]
    async fn the_whole_session_of_a_program_is_lowered() {
        if !sessions_compete() || tool("setsid").is_none() {
            return;
        }
        let mut child = Command::new("setsid").args(["sleep", "5"]).spawn().unwrap();
        assert!(lower(child.id(), std::process::id(), 19).await);
        let text = std::fs::read_to_string(format!("/proc/{}/autogroup", child.id())).unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(text.trim().ends_with("nice 19"), "{text}");
    }
}
