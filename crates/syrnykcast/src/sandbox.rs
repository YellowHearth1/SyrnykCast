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

/// Restricts this process and its future children to the listed locations.
///
/// Must be called before other threads start: Landlock applies per thread.
///
/// # Errors
/// Fails when the rules cannot be built or applied.
pub fn restrict(data_dir: &Path) -> Result<SandboxState, landlock::RulesetError> {
    let mut read_only: Vec<PathBuf> = READ_ONLY.iter().map(PathBuf::from).collect();
    if cfg!(debug_assertions) {
        // Debug builds read the web files from the source tree.
        read_only.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"));
    }
    let read_write = vec![
        data_dir.to_owned(),
        PathBuf::from("/dev/null"),
        PathBuf::from("/dev/urandom"),
    ];
    apply(read_only, read_write)
}

/// Restricts the encoder helper: it may inspect the system but still not personal files.
///
/// # Errors
/// Fails when the rules cannot be built or applied.
pub fn restrict_probe(data_dir: &Path) -> Result<SandboxState, landlock::RulesetError> {
    let read_only = PROBE_READ_ONLY.iter().map(PathBuf::from).collect();
    let mut read_write: Vec<PathBuf> = PROBE_READ_WRITE.iter().map(PathBuf::from).collect();
    read_write.push(data_dir.to_owned());
    apply_with(read_only, read_write, true)
}

fn apply(
    read_only: Vec<PathBuf>,
    read_write: Vec<PathBuf>,
) -> Result<SandboxState, landlock::RulesetError> {
    apply_with(read_only, read_write, false)
}

fn apply_with(
    read_only: Vec<PathBuf>,
    read_write: Vec<PathBuf>,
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
        .restrict_self()?;
    Ok(match status.ruleset {
        RulesetStatus::FullyEnforced => SandboxState::Full,
        RulesetStatus::PartiallyEnforced => SandboxState::Partial,
        RulesetStatus::NotEnforced => SandboxState::Unavailable,
    })
}
