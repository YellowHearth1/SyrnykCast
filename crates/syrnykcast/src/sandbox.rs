//! Filesystem isolation of the server process with Linux Landlock.
//!
//! The server may run on the streamer's own computer. If a flaw is ever found in it, the process
//! still must not be able to read browser profiles, cookies, keys or documents. Landlock needs no
//! root, and its limits are inherited by every program the server starts.

use landlock::{
    ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
    path_beneath_rules,
};
use std::path::{Path, PathBuf};

const TARGET_ABI: ABI = ABI::V5;

/// System locations needed to run programs and make TLS connections. Nothing under `/home`.
const READ_ONLY: &[&str] = &[
    "/usr",
    "/lib",
    "/lib64",
    "/bin",
    "/sbin",
    "/etc/ssl",
    "/etc/ca-certificates",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/nsswitch.conf",
    "/etc/gai.conf",
    "/etc/host.conf",
    "/etc/ld.so.cache",
    "/etc/ld.so.conf",
    "/etc/ld.so.conf.d",
    "/etc/localtime",
    "/etc/services",
    "/etc/protocols",
    "/etc/OpenCL",
    "/etc/vulkan",
    "/etc/nvidia",
    "/proc/cpuinfo",
    "/proc/meminfo",
    "/proc/stat",
];

/// GPU drivers look through much of the system, so the encoder helper may read it. Home folders
/// stay out of reach, and the helper gets no TCP network access at all.
const PROBE_READ_ONLY: &[&str] = &[
    "/usr", "/lib", "/lib64", "/bin", "/sbin", "/etc", "/opt", "/sys", "/run",
];
const PROBE_READ_WRITE: &[&str] = &["/dev", "/proc", "/tmp"];

/// How far the isolation took effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxState {
    /// All requested limits are active.
    Full,
    /// The kernel supports only part of them.
    Partial,
    /// The kernel does not support Landlock.
    Unavailable,
}

fn existing(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    paths.into_iter().filter(|path| path.exists()).collect()
}

/// Restricts this process and its future children to the listed locations: the system's programs and
/// libraries to read, the data folder and `others`, the folders on other disks the owner chose for
/// clips and backups, to write, and the files of `inboxes`, folders another program writes for the
/// server, to read but not to list, run or change.
///
/// Must be called before other threads start: Landlock applies per thread.
///
/// # Errors
/// Fails when the rules cannot be built or applied.
pub fn restrict(
    data_dir: &Path,
    others: &[&Path],
    inboxes: &[&Path],
) -> Result<SandboxState, landlock::RulesetError> {
    crate::system_files::open();
    let mut read_only: Vec<PathBuf> = READ_ONLY.iter().map(PathBuf::from).collect();
    // A certificate bundle the operator chose for TLS, which may live outside /etc/ssl.
    read_only.extend(certificate_paths(|name| std::env::var_os(name)));
    if cfg!(debug_assertions) {
        // Debug builds read the web files from the source tree.
        read_only.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"));
    }
    let mut read_write = vec![
        data_dir.to_owned(),
        PathBuf::from("/dev/null"),
        PathBuf::from("/dev/urandom"),
    ];
    read_write.extend(others.iter().map(|folder| folder.to_path_buf()));
    let inboxes = inboxes.iter().map(|folder| folder.to_path_buf()).collect();
    apply_with(read_only, read_write, inboxes, false)
}

/// The certificate file and folder named by `SSL_CERT_FILE` and `SSL_CERT_DIR`, the variables the
/// TLS library reads. Without them in reach the server cannot make a single HTTPS request when the
/// operator keeps the certificates elsewhere, for example behind a company proxy. Only those exact
/// paths are opened, read-only; `SSL_CERT_DIR` may list several folders separated by colons.
fn certificate_paths(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(file) = var("SSL_CERT_FILE").filter(|value| !value.is_empty()) {
        paths.push(PathBuf::from(file));
    }
    if let Some(dirs) = var("SSL_CERT_DIR") {
        paths.extend(std::env::split_paths(&dirs).filter(|dir| !dir.as_os_str().is_empty()));
    }
    paths.retain(|path| path.is_absolute());
    paths
}

/// Restricts the encoder helper: it may inspect the system but still not personal files.
///
/// # Errors
/// Fails when the rules cannot be built or applied.
pub fn restrict_probe(data_dir: &Path) -> Result<SandboxState, landlock::RulesetError> {
    let read_only = PROBE_READ_ONLY.iter().map(PathBuf::from).collect();
    let mut read_write: Vec<PathBuf> = PROBE_READ_WRITE.iter().map(PathBuf::from).collect();
    read_write.push(data_dir.to_owned());
    apply_with(read_only, read_write, Vec::new(), true)
}

fn apply_with(
    read_only: Vec<PathBuf>,
    read_write: Vec<PathBuf>,
    inboxes: Vec<PathBuf>,
    block_tcp: bool,
) -> Result<SandboxState, landlock::RulesetError> {
    let mut ruleset = Ruleset::default().handle_access(AccessFs::from_all(TARGET_ABI))?;
    if block_tcp {
        ruleset = ruleset.handle_access(AccessNet::from_all(TARGET_ABI))?;
    }
    let status = ruleset
        .create()?
        .add_rules(path_beneath_rules(
            existing(read_only),
            AccessFs::from_read(TARGET_ABI),
        ))?
        .add_rules(path_beneath_rules(
            existing(read_write),
            AccessFs::from_all(TARGET_ABI),
        ))?
        .add_rules(path_beneath_rules(existing(inboxes), AccessFs::ReadFile))?
        .restrict_self()?;
    Ok(match status.ruleset {
        RulesetStatus::FullyEnforced => SandboxState::Full,
        RulesetStatus::PartiallyEnforced => SandboxState::Partial,
        RulesetStatus::NotEnforced => SandboxState::Unavailable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system_files::{self, SystemFile};
    use std::ffi::OsString;

    #[test]
    fn the_isolated_server_reaches_the_clips_disk_and_the_mounts_but_nothing_beside() {
        // Landlock limits only the thread that asks for it here.
        std::thread::spawn(|| {
            let base = std::env::temp_dir().join(format!("syrnyk-isolated-{}", std::process::id()));
            let (data, clips) = (base.join("data"), base.join("other-disk/clips"));
            std::fs::create_dir_all(&data).unwrap();
            std::fs::create_dir_all(&clips).unwrap();
            let inbox = base.join("jar-reader");
            std::fs::create_dir_all(&inbox).unwrap();
            std::fs::write(inbox.join("donations.json"), b"old").unwrap();
            // Another program replaces its file by a new one; its thread starts before the isolation.
            let (replace, asked) = std::sync::mpsc::channel::<()>();
            let folder = inbox.clone();
            let other_program = std::thread::spawn(move || {
                if asked.recv().is_ok() {
                    std::fs::write(folder.join("next"), b"new").unwrap();
                    std::fs::rename(folder.join("next"), folder.join("donations.json")).unwrap();
                }
            });
            if restrict(&data, &[&clips], &[&inbox]).unwrap() == SandboxState::Unavailable {
                return;
            }
            std::fs::write(data.join("a"), b"x").unwrap();
            std::fs::write(clips.join("1.mp4"), b"x").unwrap();
            assert!(std::fs::write(base.join("other-disk/else"), b"x").is_err());
            assert_eq!(std::fs::read(inbox.join("donations.json")).unwrap(), b"old");
            replace.send(()).unwrap();
            other_program.join().unwrap();
            assert_eq!(std::fs::read(inbox.join("donations.json")).unwrap(), b"new");
            assert!(std::fs::write(inbox.join("donations.json"), b"x").is_err());
            assert!(std::fs::read_dir(&inbox).is_err());
            assert!(std::fs::read("/proc/self/mountinfo").is_err());
            for _ in 0..2 {
                let mounts = system_files::read(SystemFile::MountInfo).unwrap();
                assert!(mounts.contains(" / "), "{mounts}");
            }
            std::fs::remove_dir_all(&base).ok();
        })
        .join()
        .unwrap();
    }

    #[test]
    fn the_operators_certificates_stay_readable() {
        let env = |name: &str| match name {
            "SSL_CERT_FILE" => Some(OsString::from("/srv/proxy/ca.pem")),
            "SSL_CERT_DIR" => Some(OsString::from("/opt/certs::relative/dir")),
            _ => None,
        };
        assert_eq!(
            certificate_paths(env),
            [
                PathBuf::from("/srv/proxy/ca.pem"),
                PathBuf::from("/opt/certs")
            ]
        );
        assert!(certificate_paths(|_| None).is_empty());
    }
}
