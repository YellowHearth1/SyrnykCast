//! Side work of the isolated server gives way to programs of other sessions, OBS and the game among
//! them (В-689): the helper lowers the session of a program that the server has started.
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use syrnyk_media::gives_way::sessions_compete;

/// The helper of this test, which takes the place of the server.
struct Helper {
    child: Child,
    input: ChildStdin,
    answers: Receiver<String>,
}

impl Helper {
    fn start(data: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_syrnykcast"))
            .args(["probe-helper", "--env"])
            .env("SYRNYKCAST_BASE_URL", "https://stream.example.ua")
            .env("SYRNYKCAST_DATA_DIR", data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let (found, answers) = channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                let _ = found.send(line);
            }
        });
        Self {
            child,
            input,
            answers,
        }
    }

    fn ask(&mut self, request: &str) -> String {
        writeln!(self.input, "{{\"id\":1,\"request\":{request}}}").unwrap();
        // A helper that does not know the request never answers.
        let line = self.answers.recv_timeout(Duration::from_secs(20)).unwrap();
        let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
        answer["answer"].to_string()
    }

    fn give_way(&mut self, pid: u32, priority: u8) -> String {
        self.ask(&format!(
            "{{\"op\":\"give_way\",\"pid\":{pid},\"priority\":{priority}}}"
        ))
    }
}

/// `/autogroup-12 nice 0` of a process.
fn session(pid: u32) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/autogroup")).unwrap_or_default()
}

fn stop(mut child: Child) {
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn the_helper_lowers_only_programs_of_the_server() {
    let data = std::env::temp_dir().join(format!("syrnyk-gives-way-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    let mut helper = Helper::start(&data);
    assert_eq!(
        helper.ask("{\"op\":\"sessions_compete\"}"),
        sessions_compete().to_string()
    );
    if sessions_compete() && std::path::Path::new("/usr/bin/setsid").exists() {
        let own = Command::new("setsid")
            .args(["sleep", "30"])
            .spawn()
            .unwrap();
        assert_eq!(helper.give_way(own.id(), 19), "true");
        assert!(
            session(own.id()).trim().ends_with(" 19"),
            "{}",
            session(own.id())
        );
        stop(own);

        // A program of somebody else: its parent is not the server.
        let mut shell = Command::new("sh")
            .args(["-c", "setsid sleep 30 & echo $!; wait"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(shell.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let stranger: u32 = line.trim().parse().unwrap();
        assert_eq!(helper.give_way(stranger, 19), "false");
        assert!(
            session(stranger).trim().ends_with(" 0"),
            "{}",
            session(stranger)
        );
        Command::new("kill")
            .arg(stranger.to_string())
            .status()
            .unwrap();
        stop(shell);
    }
    // Never higher than usual, and never the first process of the system.
    assert_eq!(helper.give_way(std::process::id(), 0), "null");
    assert_eq!(helper.give_way(1, 19), "null");
    stop(helper.child);
    std::fs::remove_dir_all(&data).unwrap();
}
