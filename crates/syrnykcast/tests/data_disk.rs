//! The real program refuses a data folder on a disk that is not mounted (requirement В-506), and
//! `check` reports the disk without creating the folder.

use std::process::Command;

fn config(dir: &std::path::Path, data_dir: &str) -> std::io::Result<std::path::PathBuf> {
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        format!(
            "base_url = \"http://127.0.0.1:18399\"\nbind = \"127.0.0.1:18399\"\ndata_dir = \"{data_dir}\"\ntrusted_proxy = false\n[media]\nudp_bind = \"127.0.0.1:18398\"\nannounce = \"127.0.0.1:18398\"\n"
        ),
    )?;
    Ok(path)
}

#[test]
fn a_data_folder_on_a_missing_removable_disk_is_refused_and_not_created() {
    let dir = std::env::temp_dir().join(format!("syrnyk-data-disk-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Desktops mount removable disks here; this one does not exist.
    let missing = format!(
        "/run/media/nobody-{}/NoSuchDisk/syrnykcast",
        std::process::id()
    );
    let path = config(&dir, &missing).unwrap();
    for command in ["check", "serve"] {
        let output = Command::new(env!("CARGO_BIN_EXE_syrnykcast"))
            .args([command, "--config"])
            .arg(&path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{command}: {text}");
        assert!(text.contains("не підключено"), "{command}: {text}");
    }
    assert!(!std::path::Path::new(&missing).exists());

    // A folder that does not exist yet on the system disk is fine and stays uncreated.
    let fresh = dir.join("not-yet");
    let path = config(&dir, &fresh.display().to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_syrnykcast"))
        .args(["check", "--config"])
        .arg(&path)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("ще не існує"), "{text}");
    assert!(!fresh.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
