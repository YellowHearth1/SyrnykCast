//! What `scripts/check.sh` says about room on the disk (`scripts/lib/disk-room.sh`), with a made-up
//! disk and a made-up `cargo`.

#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const GIB_KB: u64 = 1024 * 1024;

fn program(folder: &Path, name: &str, script: &str) {
    let path = folder.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Runs the real script, whose first check fails at once, on a disk with `free_kb` of room.
fn checks(name: &str, free_kb: u64, built: bool) -> Output {
    let folder = std::env::temp_dir().join(format!("syrnyk-room-{name}-{}", std::process::id()));
    let target = folder.join("target");
    std::fs::create_dir_all(if built {
        target.join("debug")
    } else {
        folder.clone()
    })
    .unwrap();
    program(&folder, "cargo", "echo 'a mistake' >&2; exit 3");
    program(
        &folder,
        "df",
        &format!(
            "echo 'Filesystem 1024-blocks Used Available Capacity Mounted on'; echo 'disk 1 1 {free_kb} 1% /'"
        ),
    );
    let path = std::env::var("PATH").unwrap();
    let output = Command::new("bash")
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check.sh"))
        .env("PATH", format!("{}:{path}", folder.display()))
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .expect("bash runs");
    std::fs::remove_dir_all(&folder).unwrap();
    output
}

fn said(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn a_fresh_copy_is_told_how_much_room_the_checks_take() {
    let output = checks("fresh", 10 * GIB_KB, false);
    let (words, mistakes) = said(&output);
    assert!(words.contains("вільно 10 ГБ"), "{words}");
    assert!(words.contains("до 25 ГБ"), "{words}");
    assert!(!mistakes.contains("не лишилося місця"), "{mistakes}");
    assert_eq!(output.status.code(), Some(3), "the mistake stays as it is");
}

#[test]
fn a_copy_that_was_built_before_needs_less() {
    let (words, _) = said(&checks("built", 10 * GIB_KB, true));
    assert!(!words.contains("На диску"), "{words}");
    let (words, _) = said(&checks("built-little", 2 * GIB_KB, true));
    assert!(words.contains("до 5 ГБ"), "{words}");
}

#[test]
fn a_failure_on_a_full_disk_names_the_disk() {
    let output = checks("full", 100 * 1024, true);
    let (_, mistakes) = said(&output);
    assert!(mistakes.contains("a mistake"), "{mistakes}");
    assert!(mistakes.contains("не лишилося місця"), "{mistakes}");
    assert!(mistakes.contains("cargo clean"), "{mistakes}");
    assert_eq!(output.status.code(), Some(3));
}
