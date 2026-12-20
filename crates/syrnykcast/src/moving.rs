//! Moving the site to another computer (В-471): from a PC to a VPS, from a VPS
//! to a home server, between Docker and the plain program.
//!
//! The archive is an ordinary tar file that any archiver opens. Its first entry,
//! `MANIFEST.json`, lists every file with its size and SHA-256, so the import proves byte for byte
//! that nothing was lost or changed on the way, and refuses an archive that was. The database is a
//! consistent snapshot (`VACUUM INTO`), so an export works while the site is running. An import
//! never deletes anything: the data it replaces moves into a `before-import-…` folder next to the
//! new data, so going back is one move away.

use crate::db::DbError;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

/// Name of the format inside the manifest.
const FORMAT: &str = "syrnykcast-move";
/// Version of the archive layout.
const LAYOUT: u32 = 1;
/// The manifest, always the first entry.
const MANIFEST: &str = "MANIFEST.json";
/// The database file in the data folder.
pub const DATABASE: &str = "syrnykcast.db";
/// Files of the data folder an archive carries, besides the database. The setup code, temporary
/// uploads and the database's own side files stay behind: they belong to one computer.
pub const CARRIED: &[&str] = &["secret.key", "ip-history.json", "models/nudenet-320n.onnx"];
/// A pending import uploaded through the panel, applied on the next start.
pub const PENDING: &str = "import-pending.tar";
/// Where an unfinished import unpacks before it takes the place of the data.
const UNPACKING: &str = "import-unpacking";
/// Room the disk must keep beyond the archive, so an import never fills it to the brim.
const SPARE_BYTES: u64 = 64 * 1024 * 1024;

/// One file of the archive.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManifestFile {
    /// Path inside the data folder, with `/`.
    pub path: String,
    /// Size, bytes.
    pub size: u64,
    /// SHA-256, hexadecimal.
    pub sha256: String,
}

/// What an archive holds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    /// Always `syrnykcast-move`.
    pub format: String,
    /// Layout version.
    pub layout: u32,
    /// Version of the program that made it.
    pub app_version: String,
    /// Database schema version.
    pub schema: usize,
    /// When it was made, Unix milliseconds.
    pub created_at: i64,
    /// The site's address on the old computer, for the reminder about a new address.
    pub site: String,
    /// The files.
    pub files: Vec<ManifestFile>,
}

impl Manifest {
    /// Bytes of all the files.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

/// Why moving failed; the text is for the person moving the site.
#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    /// The file is not a SyrnykCast archive.
    #[error("Це не архів перенесення SyrnykCast: {0}")]
    NotAnArchive(String),
    /// A file differs from what the manifest says.
    #[error(
        "Архів пошкоджено: файл «{0}» не збігається з описом (розмір чи контрольна сума). Скопіюйте архів ще раз; нічого не змінено."
    )]
    Damaged(String),
    /// A newer program made it.
    #[error(
        "Архів зроблено новішою версією SyrnykCast (схема бази {archive}, а ця програма знає до {known}). Оновіть програму на цьому комп'ютері й спробуйте знову; нічого не змінено."
    )]
    Newer {
        /// Schema of the archive.
        archive: usize,
        /// Schema this program knows.
        known: usize,
    },
    /// The disk is too full.
    #[error(
        "На диску замало місця: потрібно щонайменше {need} МБ, вільно {free} МБ. Звільніть місце; нічого не змінено."
    )]
    Space {
        /// Megabytes needed.
        need: u64,
        /// Megabytes free.
        free: u64,
    },
    /// The site still runs.
    #[error(
        "Сервер SyrnykCast на цьому комп'ютері ще працює. Зупиніть його, щоб перенести дані, або завантажте архів у панелі автора — тоді дані перенесуться під час наступного запуску."
    )]
    Running,
    /// Reading or writing failed.
    #[error("Не вдалося прочитати чи записати файл: {0}")]
    Disk(#[from] io::Error),
    /// The database failed.
    #[error("Не вдалося зробити знімок бази: {0}")]
    Database(String),
}

impl From<rusqlite::Error> for MoveError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error.to_string())
    }
}

impl From<DbError> for MoveError {
    fn from(error: DbError) -> Self {
        Self::Database(error.to_string())
    }
}

fn sha256_of(path: &Path) -> io::Result<(u64, String)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 256 * 1024];
    let mut size = 0_u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((size, hex::encode(hasher.finalize())))
}

/// Makes a consistent copy of the database at `target`; works while the server runs.
///
/// # Errors
/// Fails when the database cannot be read or the copy cannot be written.
pub fn snapshot(database: &Path, target: &Path) -> Result<(), MoveError> {
    if target.exists() {
        fs::remove_file(target)?;
    }
    let connection = Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.execute("VACUUM INTO ?1", [target.to_string_lossy().into_owned()])?;
    Ok(())
}

/// Writes an archive of the data folder to `out`, from a database snapshot already made at
/// `database_copy`. Writes to a side file first and renames it, so a half-written archive never
/// carries the final name, and then reads it back to prove it.
///
/// # Errors
/// Fails when a file cannot be read or the archive cannot be written.
pub fn write_archive(
    data_dir: &Path,
    database_copy: &Path,
    site: &str,
    out: &Path,
) -> Result<Manifest, MoveError> {
    let schema = Connection::open(database_copy)?
        .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .map(|version| usize::try_from(version).unwrap_or(0))?;
    let mut sources: Vec<(String, PathBuf)> = vec![(DATABASE.to_owned(), database_copy.to_owned())];
    for name in CARRIED {
        let path = data_dir.join(name);
        if path.is_file() {
            sources.push(((*name).to_owned(), path));
        }
    }
    let mut files = Vec::new();
    for (name, path) in &sources {
        let (size, sha256) = sha256_of(path)?;
        files.push(ManifestFile {
            path: (*name).clone(),
            size,
            sha256,
        });
    }
    let manifest = Manifest {
        format: FORMAT.into(),
        layout: LAYOUT,
        app_version: env!("CARGO_PKG_VERSION").into(),
        schema,
        created_at: syrnyk_bridge::now_ms(),
        site: site.to_owned(),
        files,
    };
    let partial = out.with_extension("part");
    {
        let mut builder = tar::Builder::new(BufWriter::new(File::create(&partial)?));
        builder.mode(tar::HeaderMode::Deterministic);
        let text = serde_json::to_vec_pretty(&manifest)
            .map_err(|error| MoveError::NotAnArchive(error.to_string()))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        header.set_mode(0o600);
        header.set_cksum();
        builder.append_data(&mut header, MANIFEST, text.as_slice())?;
        for (name, path) in &sources {
            let mut header = tar::Header::new_gnu();
            header.set_size(fs::metadata(path)?.len());
            header.set_mode(0o600);
            header.set_cksum();
            builder.append_data(&mut header, format!("data/{name}"), File::open(path)?)?;
        }
        let mut writer = builder.into_inner()?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
    }
    fs::rename(&partial, out)?;
    // Read back what landed on the disk: an archive that cannot prove itself is not finished.
    verify(out)?;
    Ok(manifest)
}

/// Whether a path from an archive is a plain relative path inside the data folder.
fn safe_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// Reads the whole archive and checks every file against the manifest; with `unpack_to`, writes
/// the files there as well. Nothing outside the listed files is accepted, and no path may leave
/// the folder.
fn read_archive(archive: &Path, unpack_to: Option<&Path>) -> Result<Manifest, MoveError> {
    let mut reader = tar::Archive::new(File::open(archive)?);
    let mut entries = reader.entries()?;
    let mut first = entries
        .next()
        .ok_or_else(|| MoveError::NotAnArchive("файл порожній".into()))??;
    if first.path()?.as_ref() != Path::new(MANIFEST) {
        return Err(MoveError::NotAnArchive(
            "немає опису MANIFEST.json на початку".into(),
        ));
    }
    let mut text = Vec::new();
    first.by_ref().take(1024 * 1024).read_to_end(&mut text)?;
    let manifest: Manifest = serde_json::from_slice(&text)
        .map_err(|_| MoveError::NotAnArchive("опис MANIFEST.json не читається".into()))?;
    if manifest.format != FORMAT || manifest.layout != LAYOUT {
        return Err(MoveError::NotAnArchive("невідомий формат".into()));
    }
    let mut seen = Vec::new();
    for entry in entries {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let name = path
            .strip_prefix("data")
            .ok()
            .filter(|inner| safe_path(inner))
            .map(|inner| inner.to_string_lossy().replace('\\', "/"))
            .ok_or_else(|| MoveError::NotAnArchive(format!("зайвий файл «{}»", path.display())))?;
        let listed = manifest
            .files
            .iter()
            .find(|file| file.path == name)
            .ok_or_else(|| MoveError::NotAnArchive(format!("файлу «{name}» немає в описі")))?;
        if seen.contains(&name) {
            return Err(MoveError::NotAnArchive(format!("файл «{name}» двічі")));
        }
        let mut hasher = Sha256::new();
        let mut size = 0_u64;
        let mut output = match unpack_to {
            Some(folder) => {
                let target = folder.join(&name);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                Some(BufWriter::new(File::create(target)?))
            }
            None => None,
        };
        let mut buffer = vec![0_u8; 256 * 1024];
        loop {
            let read = entry.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            size += read as u64;
            if let Some(output) = output.as_mut() {
                output.write_all(&buffer[..read])?;
            }
        }
        if let Some(mut output) = output {
            output.flush()?;
            output.get_ref().sync_all()?;
        }
        if size != listed.size || hex::encode(hasher.finalize()) != listed.sha256 {
            return Err(MoveError::Damaged(name));
        }
        seen.push(name);
    }
    if let Some(missing) = manifest
        .files
        .iter()
        .find(|file| !seen.contains(&file.path))
    {
        return Err(MoveError::Damaged(missing.path.clone()));
    }
    if !seen.iter().any(|name| name == DATABASE) {
        return Err(MoveError::NotAnArchive("у ньому немає бази".into()));
    }
    Ok(manifest)
}

/// Checks an archive byte for byte without changing anything.
///
/// # Errors
/// Fails for a damaged or foreign archive.
pub fn verify(archive: &Path) -> Result<Manifest, MoveError> {
    read_archive(archive, None)
}

/// Whether the server answers at its address, so an import does not pull the data from under it.
#[must_use]
pub fn server_running(bind: std::net::SocketAddr) -> bool {
    std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], bind.port())),
        std::time::Duration::from_millis(500),
    )
    .is_ok()
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// What the archive held.
    pub manifest: Manifest,
    /// Where the replaced data went, if there was any.
    pub kept: Option<PathBuf>,
}

/// Puts an archive's data in place of the data folder's. The old data moves into a
/// `before-import-…` folder inside the data folder (inside, so it works when the data folder is a
/// Docker volume that cannot be renamed). The archive is checked in full before anything moves,
/// unpacked aside, checked again, and only then put in place.
///
/// # Errors
/// Fails for a damaged, foreign or newer archive, a full disk, or a disk error; nothing changes
/// unless the very last renames fail.
pub fn import(data_dir: &Path, archive: &Path) -> Result<Imported, MoveError> {
    let manifest = verify(archive)?;
    let known = crate::db::schema_version();
    if manifest.schema > known {
        return Err(MoveError::Newer {
            archive: manifest.schema,
            known,
        });
    }
    fs::create_dir_all(data_dir)?;
    let need = manifest.total_bytes() + SPARE_BYTES;
    if let Some(free) = crate::disk::free_bytes(data_dir)
        && free < need
    {
        return Err(MoveError::Space {
            need: need.div_ceil(1024 * 1024),
            free: free / (1024 * 1024),
        });
    }
    let unpacking = data_dir.join(UNPACKING);
    if unpacking.exists() {
        fs::remove_dir_all(&unpacking)?;
    }
    fs::create_dir_all(&unpacking)?;
    if let Err(error) = read_archive(archive, Some(&unpacking)) {
        fs::remove_dir_all(&unpacking)?;
        return Err(error);
    }
    // Everything checked: the old data steps aside, the new takes its place.
    let stamp = syrnyk_bridge::now_ms();
    let kept_folder = data_dir.join(format!("before-import-{stamp}"));
    let mut kept = None;
    for entry in fs::read_dir(data_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == UNPACKING || name == PENDING || name.starts_with("before-import-") {
            continue;
        }
        if kept.is_none() {
            fs::create_dir_all(&kept_folder)?;
            kept = Some(kept_folder.clone());
        }
        fs::rename(entry.path(), kept_folder.join(entry.file_name()))?;
    }
    for entry in fs::read_dir(&unpacking)? {
        let entry = entry?;
        fs::rename(entry.path(), data_dir.join(entry.file_name()))?;
    }
    fs::remove_dir_all(&unpacking)?;
    Ok(Imported { manifest, kept })
}

/// Applies an archive uploaded through the panel, before the server opens its database.
///
/// # Errors
/// Fails like [`import`]; the pending archive then stays for another try.
pub fn apply_pending(data_dir: &Path) -> Result<Option<Imported>, MoveError> {
    let pending = data_dir.join(PENDING);
    if !pending.is_file() {
        return Ok(None);
    }
    let imported = import(data_dir, &pending)?;
    fs::remove_file(&pending)?;
    Ok(Some(imported))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "syrnyk-move-{name}-{}",
            crate::crypto::random_id().unwrap()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    /// A data folder with a small database, a key and a model file.
    fn old_site() -> PathBuf {
        let data = folder("old");
        let connection = Connection::open(data.join(DATABASE)).unwrap();
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL; CREATE TABLE notes (text TEXT); INSERT INTO notes VALUES ('сирники'); PRAGMA user_version = 3;",
            )
            .unwrap();
        fs::write(data.join("secret.key"), [7_u8; 32]).unwrap();
        fs::create_dir_all(data.join("models")).unwrap();
        fs::write(data.join("models/nudenet-320n.onnx"), b"model").unwrap();
        fs::write(data.join("setup-code"), b"one computer only").unwrap();
        data
    }

    fn export(data: &Path, out: &Path) -> Manifest {
        let copy = data.join("export-copy.db");
        snapshot(&data.join(DATABASE), &copy).unwrap();
        let manifest = write_archive(data, &copy, "https://stream.example.ua", out).unwrap();
        fs::remove_file(copy).unwrap();
        manifest
    }

    #[test]
    fn an_archive_moves_every_file_byte_for_byte_and_keeps_the_old_data() {
        let old = old_site();
        let archive = old.join("move.tar");
        let manifest = export(&old, &archive);
        assert_eq!(manifest.schema, 3);
        let names: Vec<&str> = manifest
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(names, [DATABASE, "secret.key", "models/nudenet-320n.onnx"]);

        // A new computer that already ran once: its data steps aside, not away.
        let new = folder("new");
        fs::write(new.join("secret.key"), [1_u8; 32]).unwrap();
        let imported = import(&new, &archive).unwrap();
        let kept = imported.kept.unwrap();
        assert_eq!(fs::read(kept.join("secret.key")).unwrap(), [1_u8; 32]);
        assert_eq!(fs::read(new.join("secret.key")).unwrap(), [7_u8; 32]);
        assert_eq!(
            fs::read(new.join("models/nudenet-320n.onnx")).unwrap(),
            b"model"
        );
        assert!(
            !new.join("setup-code").exists(),
            "the setup code stays on its computer"
        );
        let text: String = Connection::open(new.join(DATABASE))
            .unwrap()
            .query_row("SELECT text FROM notes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(text, "сирники");
        for file in &manifest.files {
            assert_eq!(sha256_of(&new.join(&file.path)).unwrap().1, file.sha256);
        }
    }

    #[test]
    fn a_damaged_or_foreign_archive_changes_nothing() {
        let old = old_site();
        let archive = old.join("move.tar");
        export(&old, &archive);
        // One flipped byte inside the key's contents.
        let mut bytes = fs::read(&archive).unwrap();
        let at = bytes
            .windows(32)
            .position(|window| window == [7_u8; 32])
            .unwrap();
        bytes[at] ^= 1;
        let damaged = old.join("damaged.tar");
        fs::write(&damaged, &bytes).unwrap();
        let new = folder("untouched");
        fs::write(new.join("secret.key"), [1_u8; 32]).unwrap();
        assert!(
            matches!(import(&new, &damaged), Err(MoveError::Damaged(name)) if name == "secret.key")
        );
        assert_eq!(fs::read(new.join("secret.key")).unwrap(), [1_u8; 32]);
        assert!(!new.join(UNPACKING).exists());

        // A tar that is not ours.
        let foreign = old.join("foreign.tar");
        {
            let mut builder = tar::Builder::new(File::create(&foreign).unwrap());
            let mut header = tar::Header::new_gnu();
            header.set_size(5);
            header.set_cksum();
            builder
                .append_data(&mut header, "notes.txt", &b"hello"[..])
                .unwrap();
            builder.finish().unwrap();
        }
        assert!(matches!(verify(&foreign), Err(MoveError::NotAnArchive(_))));
    }

    #[test]
    fn paths_may_not_leave_the_folder() {
        assert!(safe_path(Path::new("models/nudenet-320n.onnx")));
        assert!(!safe_path(Path::new("../etc/passwd")));
        assert!(!safe_path(Path::new("/etc/passwd")));
        assert!(!safe_path(Path::new("models/../../x")));
        assert!(!safe_path(Path::new("")));
    }

    #[test]
    fn a_newer_archive_is_refused() {
        let old = old_site();
        Connection::open(old.join(DATABASE))
            .unwrap()
            .execute_batch("PRAGMA user_version = 9999;")
            .unwrap();
        let archive = old.join("move.tar");
        export(&old, &archive);
        let new = folder("older-program");
        assert!(matches!(
            import(&new, &archive),
            Err(MoveError::Newer { archive: 9999, .. })
        ));
    }
}
