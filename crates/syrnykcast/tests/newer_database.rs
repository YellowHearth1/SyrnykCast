//! Going back to an older version after an update: the real program does not write into a database
//! that a newer one has changed, says which copy brings the site back, and that command works.

#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use syrnykcast::config::Config;
use syrnykcast::db::{Db, schema_version, stored_version};

const PORT: u16 = 18_396;

fn site(name: &str) -> (PathBuf, Config) {
    let dir = std::env::temp_dir().join(format!("syrnyk-newer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let path = dir.join("config.toml");
    let text = format!(
        "base_url = \"http://127.0.0.1:{PORT}\"\nbind = \"127.0.0.1:{PORT}\"\ndata_dir = \"{}\"\ntrusted_proxy = false\n[media]\nudp_bind = \"127.0.0.1:18395\"\nannounce = \"127.0.0.1:18395\"\n",
        dir.join("data").display()
    );
    std::fs::write(&path, text).unwrap();
    let config = Config::load(&path).unwrap();
    (dir, config)
}

fn set_version(database: &Path, version: usize) {
    rusqlite::Connection::open(database)
        .unwrap()
        .pragma_update(None, "user_version", i64::try_from(version).unwrap())
        .unwrap();
}

fn program(command: &str, dir: &Path) -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_syrnykcast"));
    program
        .arg(command)
        .arg("--config")
        .arg(dir.join("config.toml"));
    program
}

/// Whether the site answers within the time a debug build needs to start.
fn answers() -> bool {
    let until = Instant::now() + Duration::from_secs(60);
    while Instant::now() < until {
        if let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", PORT)) {
            let _ = stream.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n");
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer);
            if answer.contains(" 200 ") {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn an_older_version_leaves_a_newer_database_alone_and_names_the_copy_to_go_back_to() {
    let (dir, config) = site("back");
    let database = config.data_dir.join("syrnykcast.db");
    drop(Db::open(&database).unwrap());
    std::fs::write(config.data_dir.join("secret.key"), [7_u8; 32]).unwrap();
    // Three copies: one from this version, one from before it, and the newest from the next one.
    let ours = syrnykcast::backups::make(&config, true, false, 3).unwrap();
    std::thread::sleep(Duration::from_millis(3));
    set_version(&database, schema_version() + 1);
    let next = syrnykcast::backups::make(&config, false, false, 3).unwrap();
    let before = std::fs::read(&database).unwrap();

    let output = program("serve", &dir).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("новіша версія SyrnykCast"), "{said}");
    assert!(said.contains(&ours.name), "{said}");
    assert!(!said.contains(&next.name), "{said}");
    assert_eq!(std::fs::read(&database).unwrap(), before, "nothing written");
    assert_eq!(stored_version(&database), Some(schema_version() + 1));

    // The command from the message, as a shell would read it.
    let command = said
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("sudo -u syrnykcast syrnykcast import ")
        })
        .unwrap();
    let words: Vec<&str> = command.split('\'').map(str::trim).collect();
    assert_eq!(words.first(), Some(&"--config"));
    let back = program("import", &dir).arg(words[3]).output().unwrap();
    assert!(back.status.success(), "{back:?}");
    assert_eq!(stored_version(&database), Some(schema_version()));
    let copies = syrnykcast::backups::list(&syrnykcast::backups::folder(&config));
    assert_eq!(copies.len(), 2, "the copies stay in their folder");

    // Without a copy it can read, the program says so instead of naming the wrong one.
    set_version(&database, schema_version() + 1);
    std::fs::remove_file(config.data_dir.join("backups").join(&ours.name)).unwrap();
    let output = program("serve", &dir).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("такого немає"), "{said}");
    assert!(!said.contains(&next.name), "{said}");

    // Whoever accepts the risk starts it all the same.
    let mut running = program("serve", &dir)
        .env("SYRNYKCAST_NEWER_DATABASE", "1")
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let up = answers();
    let _ = running.kill();
    let _ = running.wait();
    assert!(up, "the server starts when it is asked to");
    std::fs::remove_dir_all(&dir).unwrap();
}
