//! Files of the system that the server reads again and again although its isolation does not let it
//! open them: they are opened before the isolation begins and read through the same handles after.
//!
//! None of them holds anything personal, but a rule for `/proc` would open every process of the
//! user, and the kernel makes these files anew as needed, so a rule for one of them does not last.

use std::fs::File;
use std::io::{Read, Seek};
use std::sync::{Mutex, OnceLock, PoisonError};

/// A file of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemFile {
    /// Disks this computer mounts by itself. A change is seen after a restart.
    Fstab,
    /// What is mounted now.
    MountInfo,
    /// The network's routes.
    Routes,
    /// Processor time since the computer started.
    Processor,
    /// The computer's memory.
    Memory,
    /// Bytes that went through each network card.
    Traffic,
    /// This process's own memory.
    OwnMemory,
}

impl SystemFile {
    const COUNT: usize = 7;
    /// In the order of the variants: a file is found by its number.
    const ALL: [Self; Self::COUNT] = [
        Self::Fstab,
        Self::MountInfo,
        Self::Routes,
        Self::Processor,
        Self::Memory,
        Self::Traffic,
        Self::OwnMemory,
    ];

    fn path(self) -> &'static str {
        match self {
            Self::Fstab => "/etc/fstab",
            Self::MountInfo => "/proc/self/mountinfo",
            Self::Routes => "/proc/net/route",
            Self::Processor => "/proc/stat",
            Self::Memory => "/proc/meminfo",
            Self::Traffic => "/proc/net/dev",
            Self::OwnMemory => "/proc/self/statm",
        }
    }
}

static OPENED: OnceLock<[Option<Mutex<File>>; SystemFile::COUNT]> = OnceLock::new();

/// Opens the files; called right before the isolation begins.
pub fn open() {
    OPENED.get_or_init(|| SystemFile::ALL.map(|file| File::open(file.path()).ok().map(Mutex::new)));
}

/// What the file holds now, or `None` when it cannot be read.
#[must_use]
pub fn read(file: SystemFile) -> Option<String> {
    let Some(opened) = OPENED.get() else {
        return std::fs::read_to_string(file.path()).ok();
    };
    let mut handle = opened[file as usize]
        .as_ref()?
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut text = String::new();
    handle.rewind().ok()?;
    handle.read_to_string(&mut text).ok()?;
    Some(text)
}
