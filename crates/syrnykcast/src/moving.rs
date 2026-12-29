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
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

/// The key that opens the stored secrets; it is also what tells one site from another.
const SECRET_KEY: &str = "secret.key";
/// Name of the format inside the manifest.
const FORMAT: &str = "syrnykcast-move";
/// Version of the archive layout.
const LAYOUT: u32 = 1;
/// The manifest, always the first entry.
const MANIFEST: &str = "MANIFEST.json";
/// The database file in the data folder.
pub const DATABASE: &str = "syrnykcast.db";
/// Files of the data folder an archive carries, besides the database: the key, the tokens and keys
/// sealed with it, and the nudity filter's model. The setup code, temporary uploads and the
/// database's own side files stay behind: they belong to one computer.
pub const CARRIED: &[&str] = &[
    SECRET_KEY,
    "ip-history.json",
    crate::tunnel::TOKEN_FILE,
    crate::dyndns::TOKEN_FILE,
    crate::vps_relay::KEYS_FILE,
    "models/nudenet-320n.onnx",
];
/// Where the archive and the data folder keep the clips shown on the site.
const KEPT_CLIPS: &str = "clips/kept";
/// Finished recordings, one folder each.
const RECORDINGS: &str = "recordings";
/// Voices for reading the chat. The program beside them is built for one kind of processor, so it
/// stays behind.
const VOICES: &str = "piper";
/// Folders of the data folder an archive carries, for the panel.
pub const CARRIED_FOLDERS: &[&str] = &[KEPT_CLIPS, crate::rtmp_ingest::CERTIFICATE_FOLDER, VOICES];
/// Start of the names of folders with the data an import replaced.
pub const KEPT_ASIDE: &str = "before-import-";
/// A pending import uploaded through the panel, applied on the next start.
pub const PENDING: &str = "import-pending.tar";
/// Where an unfinished import unpacks before it takes the place of the data.
const UNPACKING: &str = "import-unpacking";
/// The longest manifest read: some hundred thousand files.
const MANIFEST_LIMIT: u64 = 64 * 1024 * 1024;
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
    /// The disk refused the last step; everything is as it was.
    #[error(
        "Не вдалося поставити нові дані на місце поточних, тож усе повернуто, як було. Перевірте, чи вистачає місця на диску й чи може програма писати в теку даних."
    )]
    Undone,
    /// The old data could not be put back after a failed import.
    #[error(
        "Перенесення зупинилося на півдорозі: {error}. Попередні дані лежать у теці {}. Перемістіть її вміст назад у теку даних або звільніть місце й запустіть програму ще раз.",
        kept.display()
    )]
    HalfDone {
        /// What stopped it.
        error: io::Error,
        /// Where the old data is.
        kept: PathBuf,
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

/// What goes into an archive besides the files that always do.
#[derive(Debug, Clone, Default)]
pub struct Contents {
    /// Where kept clips lie when it is not the data folder (`clips_dir`).
    pub clips_dir: Option<PathBuf>,
    /// The recordings of broadcasts too. They may take hundreds of gigabytes.
    pub recordings: bool,
}

/// Regular files right in `folder` that `wanted` accepts, by name.
fn files_in(folder: &Path, wanted: impl Fn(&str) -> bool) -> io::Result<Vec<(String, PathBuf)>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // A certificate may be a link to the file that is renewed elsewhere.
        if wanted(&name) && entry.path().is_file() {
            found.push((name, entry.path()));
        }
    }
    found.sort();
    Ok(found)
}

/// The files an archive carries besides the database, with their names inside it.
fn carried_files(data_dir: &Path, contents: &Contents) -> io::Result<Vec<(String, PathBuf)>> {
    let mut found: Vec<(String, PathBuf)> = CARRIED
        .iter()
        .map(|name| ((*name).to_owned(), data_dir.join(name)))
        .filter(|(_, path)| path.is_file())
        .collect();
    let mut add = |place: &str, files: Vec<(String, PathBuf)>| {
        for (name, path) in files {
            let name = format!("{place}/{name}");
            if !found.iter().any(|(known, _)| *known == name) {
                found.push((name, path));
            }
        }
    };
    let certificates = crate::rtmp_ingest::CERTIFICATE_FOLDER;
    add(
        certificates,
        files_in(&data_dir.join(certificates), |_| true)?,
    );
    add(
        VOICES,
        files_in(&data_dir.join(VOICES), |name| {
            name.ends_with(".onnx") || name.ends_with(".onnx.json")
        })?,
    );
    // The chosen folder first, then the data folder, as the site itself looks for a clip.
    let clip = |name: &str| name.ends_with(".mp4") || name.ends_with(".jpg");
    for folder in [contents.clips_dir.clone(), Some(data_dir.join(KEPT_CLIPS))]
        .into_iter()
        .flatten()
    {
        add(KEPT_CLIPS, files_in(&folder, clip)?);
    }
    if contents.recordings {
        for folder in crate::recordings::finished_folders(&data_dir.join(RECORDINGS)) {
            let name = folder.file_name().unwrap_or_default().to_string_lossy();
            add(
                &format!("{RECORDINGS}/{name}"),
                files_in(&folder, |_| true)?,
            );
        }
    }
    Ok(found)
}

/// Bytes the recordings add to an archive.
#[must_use]
pub fn recordings_size(data_dir: &Path) -> u64 {
    crate::recordings::finished_folders(&data_dir.join(RECORDINGS))
        .iter()
        .filter_map(|folder| files_in(folder, |_| true).ok())
        .flatten()
        .filter_map(|(_, path)| fs::metadata(path).ok())
        .map(|facts| facts.len())
        .sum()
}

/// Refuses an archive the disk under `out` has no room for.
fn check_room(out: &Path, sources: &[(String, PathBuf)]) -> Result<(), MoveError> {
    let folder = out
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut need = SPARE_BYTES;
    for (_, path) in sources {
        // Every file starts on a new block of the archive after its header.
        need += fs::metadata(path)?.len() + 1024;
    }
    match crate::disk::free_bytes(folder) {
        Some(free) if free < need => Err(MoveError::Space {
            need: need.div_ceil(1024 * 1024),
            free: free / (1024 * 1024),
        }),
        _ => Ok(()),
    }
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
    contents: &Contents,
    out: &Path,
) -> Result<Manifest, MoveError> {
    let schema = Connection::open(database_copy)?
        .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .map(|version| usize::try_from(version).unwrap_or(0))?;
    let mut sources: Vec<(String, PathBuf)> = vec![(DATABASE.to_owned(), database_copy.to_owned())];
    sources.extend(carried_files(data_dir, contents)?);
    check_room(out, &sources)?;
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

/// The description at the beginning of an archive.
fn read_manifest(entries: &mut tar::Entries<'_, File>) -> Result<Manifest, MoveError> {
    let mut first = entries
        .next()
        .ok_or_else(|| MoveError::NotAnArchive("файл порожній".into()))??;
    if first.path()?.as_ref() != Path::new(MANIFEST) {
        return Err(MoveError::NotAnArchive(
            "немає опису MANIFEST.json на початку".into(),
        ));
    }
    let mut text = Vec::new();
    first.by_ref().take(MANIFEST_LIMIT).read_to_end(&mut text)?;
    let manifest: Manifest = serde_json::from_slice(&text)
        .map_err(|_| MoveError::NotAnArchive("опис MANIFEST.json не читається".into()))?;
    if manifest.format != FORMAT || manifest.layout != LAYOUT {
        return Err(MoveError::NotAnArchive("невідомий формат".into()));
    }
    Ok(manifest)
}

/// What an archive says about itself, without reading the files in it.
///
/// # Errors
/// Fails when this is not an archive of a site.
pub fn manifest(archive: &Path) -> Result<Manifest, MoveError> {
    read_manifest(&mut tar::Archive::new(File::open(archive)?).entries()?)
}

/// Reads the whole archive and checks every file against the manifest; with `unpack_to`, writes
/// the files there as well. Nothing outside the listed files is accepted, and no path may leave
/// the folder.
fn read_archive(archive: &Path, unpack_to: Option<&Path>) -> Result<Manifest, MoveError> {
    let mut reader = tar::Archive::new(File::open(archive)?);
    let mut entries = reader.entries()?;
    let manifest = read_manifest(&mut entries)?;
    let listed: HashMap<&str, &ManifestFile> = manifest
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let mut seen = HashSet::new();
    for entry in entries {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let name = path
            .strip_prefix("data")
            .ok()
            .filter(|inner| safe_path(inner))
            .map(|inner| inner.to_string_lossy().replace('\\', "/"))
            .ok_or_else(|| MoveError::NotAnArchive(format!("зайвий файл «{}»", path.display())))?;
        let listed = listed
            .get(name.as_str())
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
        seen.insert(name);
    }
    if let Some(missing) = manifest
        .files
        .iter()
        .find(|file| !seen.contains(&file.path))
    {
        return Err(MoveError::Damaged(missing.path.clone()));
    }
    if !seen.contains(DATABASE) {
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
/// Docker volume that cannot be renamed). When a site goes back to an earlier state of its own,
/// what no archive replaces stays: the other backups, the recordings, the Piper program. The archive
/// is checked in full before anything moves, unpacked aside, checked again, and only then put in place.
///
/// # Errors
/// Fails for a damaged, foreign or newer archive, a full disk, or a disk error; nothing changes;
/// when putting them in place fails, everything is put back.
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
    let kept_folder = data_dir.join(format!("{KEPT_ASIDE}{}", syrnyk_bridge::now_ms()));
    let mut steps = Steps::default();
    let moved = if same_site(data_dir, &manifest) {
        make_way(data_dir, &kept_folder, &manifest, &mut steps)
    } else {
        step_aside(data_dir, &kept_folder, &|_| true, &mut steps)
    };
    let swapped = moved.and_then(|()| put_in_place(&unpacking, data_dir, &mut steps));
    if let Err(error) = swapped {
        // Whatever stopped it, the site goes on with the data it had.
        steps.undo().map_err(|_| MoveError::HalfDone {
            error,
            kept: kept_folder.clone(),
        })?;
        fs::remove_dir_all(&unpacking)?;
        return Err(MoveError::Undone);
    }
    fs::remove_dir_all(&unpacking)?;
    Ok(Imported {
        manifest,
        kept: kept_folder.exists().then_some(kept_folder),
    })
}

/// What an import has moved so far, so that a failure halfway can be taken back.
#[derive(Default)]
struct Steps(Vec<Step>);

enum Step {
    /// Moved from the first place to the second.
    Moved(PathBuf, PathBuf),
    /// A copy that was not there before.
    Copied(PathBuf),
    /// A folder that was not there before.
    Made(PathBuf),
}

impl Steps {
    fn rename(&mut self, from: PathBuf, to: PathBuf) -> io::Result<()> {
        fs::rename(&from, &to)?;
        self.0.push(Step::Moved(from, to));
        Ok(())
    }

    fn make_folder(&mut self, folder: &Path) -> io::Result<()> {
        if !folder.exists() {
            fs::create_dir(folder)?;
            self.0.push(Step::Made(folder.to_owned()));
        }
        Ok(())
    }

    /// Puts everything back, the latest step first.
    fn undo(self) -> io::Result<()> {
        for step in self.0.into_iter().rev() {
            match step {
                Step::Moved(from, to) => fs::rename(to, from)?,
                // The copy may have failed before the file appeared.
                Step::Copied(to) => match fs::remove_file(to) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                    _ => {}
                },
                Step::Made(folder) => fs::remove_dir(folder)?,
            }
        }
        Ok(())
    }
}

/// Whether a folder cannot be renamed because another disk or a volume is mounted on it.
fn is_mounted(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ResourceBusy | io::ErrorKind::CrossesDevices
    )
}

/// Whether the archive is an earlier state of the site in this data folder: both hold the same key.
fn same_site(data_dir: &Path, manifest: &Manifest) -> bool {
    let known = manifest
        .files
        .iter()
        .find(|file| file.path == SECRET_KEY)
        .map(|file| file.sha256.as_str());
    sha256_of(&data_dir.join(SECRET_KEY)).is_ok_and(|(_, present)| known == Some(present.as_str()))
}

/// Whether this entry of the data folder is the site's own state, which an archive replaces as a
/// whole. The rest either belongs to this computer (backups, the Piper program, the country list) or
/// is replaced file by file (recordings, voices).
fn is_state(name: &str) -> bool {
    name.starts_with(DATABASE)
        || CARRIED.contains(&name)
        || KEPT_CLIPS.split('/').next() == Some(name)
        || name == crate::rtmp_ingest::CERTIFICATE_FOLDER
}

/// Makes room for an earlier state of the same site: its state steps aside, and so does every other
/// file that the archive brings a version of. Everything else stays where it is. Moving the backups
/// aside too would leave the panel without them, and deleting the old data, as the panel reminds to do
/// later, would delete them and the recordings.
fn make_way(
    data_dir: &Path,
    kept: &Path,
    manifest: &Manifest,
    steps: &mut Steps,
) -> io::Result<()> {
    step_aside(data_dir, kept, &is_state, steps)?;
    for file in &manifest.files {
        let present = data_dir.join(&file.path);
        if fs::symlink_metadata(&present).is_err() {
            continue;
        }
        let mut parts = Path::new(&file.path).components();
        let folder = data_dir.join(
            parts
                .next()
                .map_or_else(PathBuf::new, |first| PathBuf::from(first.as_os_str())),
        );
        // A folder on a disk of its own keeps the old files on that disk.
        let mut aside = if on_one_disk(&folder, data_dir)? {
            steps.make_folder(kept)?;
            kept.join(folder.file_name().unwrap_or_default())
        } else {
            folder.join(kept.file_name().unwrap_or_default())
        };
        for part in parts {
            steps.make_folder(&aside)?;
            aside.push(part);
        }
        steps.rename(present, aside)?;
    }
    Ok(())
}

fn on_one_disk(one: &Path, other: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(fs::metadata(one)?.dev() == fs::metadata(other)?.dev())
}

/// Moves everything in `folder` that `goes` names into `kept` inside it. A folder with a disk of its
/// own mounted on it (recordings are often put on a bigger disk) stays, and its contents step aside
/// inside it.
fn step_aside(
    folder: &Path,
    kept: &Path,
    goes: &dyn Fn(&str) -> bool,
    steps: &mut Steps,
) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text == UNPACKING
            || text == PENDING
            || text == "lost+found"
            || text.starts_with(KEPT_ASIDE)
            || !goes(&text)
        {
            continue;
        }
        steps.make_folder(kept)?;
        match steps.rename(entry.path(), kept.join(&name)) {
            Err(error) if is_mounted(&error) && entry.path().is_dir() => {
                let inside = entry.path().join(kept.file_name().unwrap_or_default());
                step_aside(&entry.path(), &inside, &|_| true, steps)?;
            }
            moved => moved?,
        }
    }
    Ok(())
}

/// Moves the contents of `from` into `to`, into the folders that are there already too.
fn put_in_place(from: &Path, to: &Path, steps: &mut Steps) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            // A mounted disk, or a folder whose other files stay.
            if target.is_dir() {
                put_in_place(&entry.path(), &target, steps)?;
                continue;
            }
            match steps.rename(entry.path(), target.clone()) {
                Err(error) if is_mounted(&error) => {
                    steps.make_folder(&target)?;
                    put_in_place(&entry.path(), &target, steps)?;
                }
                moved => moved?,
            }
            continue;
        }
        match steps.rename(entry.path(), target.clone()) {
            Err(error) if is_mounted(&error) => {
                steps.0.push(Step::Copied(target.clone()));
                fs::copy(entry.path(), &target)?;
                File::open(&target)?.sync_all()?;
            }
            moved => moved?,
        }
    }
    Ok(())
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
        let everything = Contents {
            recordings: true,
            ..Contents::default()
        };
        let manifest =
            write_archive(data, &copy, "https://stream.example.ua", &everything, out).unwrap();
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

    #[test]
    fn clips_certificates_and_voices_move_and_recordings_when_asked() {
        let old = old_site();
        let elsewhere = folder("clips-disk");
        let put = |path: PathBuf, data: &[u8]| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        };
        put(old.join("clips/kept/1.mp4"), b"old clip");
        put(elsewhere.join("2.mp4"), b"clip");
        put(elsewhere.join("2.jpg"), b"frame");
        // The unfinished clip of a viewer, the program for one processor and a recording that
        // is still written stay behind.
        put(old.join("clips/7/clip.mp4"), b"working");
        put(old.join("piper/piper"), b"program");
        put(old.join("piper/uk.onnx"), b"voice");
        put(old.join("piper/uk.onnx.json"), b"{}");
        put(old.join("rtmps/fullchain.pem"), b"certificate");
        put(old.join("recordings/1700000000000/part-00000.mp4"), b"part");
        put(
            old.join("recordings/1700000009999.writing/part-00000.mp4"),
            b"now",
        );
        let copy = old.join("copy.db");
        snapshot(&old.join(DATABASE), &copy).unwrap();
        let archive = old.join("move.tar");
        let write = |recordings| {
            let contents = Contents {
                clips_dir: Some(elsewhere.clone()),
                recordings,
            };
            let made = write_archive(&old, &copy, "x", &contents, &archive).unwrap();
            let mut names: Vec<String> = made.files.into_iter().map(|file| file.path).collect();
            names.sort();
            names
        };
        let without = [
            "clips/kept/1.mp4",
            "clips/kept/2.jpg",
            "clips/kept/2.mp4",
            "models/nudenet-320n.onnx",
            "piper/uk.onnx",
            "piper/uk.onnx.json",
            "rtmps/fullchain.pem",
            "secret.key",
            "syrnykcast.db",
        ];
        assert_eq!(write(false), without);
        assert_eq!(recordings_size(&old), 4);
        let with = write(true);
        assert_eq!(with.len(), without.len() + 1);
        assert!(with.contains(&"recordings/1700000000000/part-00000.mp4".to_owned()));
        let new = folder("new");
        import(&new, &archive).unwrap();
        for (name, data) in [
            ("clips/kept/2.mp4", &b"clip"[..]),
            ("recordings/1700000000000/part-00000.mp4", b"part"),
            ("rtmps/fullchain.pem", b"certificate"),
        ] {
            assert_eq!(fs::read(new.join(name)).unwrap(), data, "{name}");
        }
        for path in [old, elsewhere, new] {
            fs::remove_dir_all(path).unwrap();
        }
    }

    /// Going back to a copy of the same site: the panel later reminds to delete the old data, so
    /// nothing that no archive replaces may be there.
    #[test]
    fn a_site_that_goes_back_keeps_its_copies_recordings_and_program() {
        let site = old_site();
        let put = |name: &str, data: &[u8]| {
            let path = site.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        };
        put("recordings/1700000000000/part-00000.mp4", b"first");
        put("piper/piper/piper", b"program");
        put("piper/uk.onnx", b"voice");
        put("rtmps/fullchain.pem", b"old certificate");
        let copy = site.join("copy.db");
        snapshot(&site.join(DATABASE), &copy).unwrap();
        let archive = folder("own-copy").join("move.tar");
        let write = |recordings| {
            let contents = Contents {
                clips_dir: None,
                recordings,
            };
            write_archive(&site, &copy, "x", &contents, &archive).unwrap();
        };
        write(false);
        // What happened after the copy.
        put("syrnykcast.db-wal", b"newer rows");
        put("recordings/1700000009999/part-00000.mp4", b"second");
        put("backups/syrnykcast-1.tar", b"a copy");
        put("rtmps/fullchain.pem", b"new certificate");
        put("clips/kept/9.mp4", b"clip of an unknown row");
        put("geo/countries.csv", b"list");
        let kept = import(&site, &archive).unwrap().kept.unwrap();
        let stay = [
            ("recordings/1700000000000/part-00000.mp4", &b"first"[..]),
            ("recordings/1700000009999/part-00000.mp4", b"second"),
            ("backups/syrnykcast-1.tar", b"a copy"),
            ("piper/piper/piper", b"program"),
            ("piper/uk.onnx", b"voice"),
            ("geo/countries.csv", b"list"),
            ("rtmps/fullchain.pem", b"old certificate"),
        ];
        for (name, data) in stay {
            assert_eq!(fs::read(site.join(name)).unwrap(), data, "{name}");
        }
        for name in ["syrnykcast.db-wal", "clips/kept/9.mp4"] {
            assert!(
                !site.join(name).exists(),
                "{name} belongs to the later state"
            );
            assert!(kept.join(name).is_file(), "{name} is kept aside");
        }
        assert_eq!(
            fs::read(kept.join("rtmps/fullchain.pem")).unwrap(),
            b"new certificate"
        );
        for name in ["recordings", "backups", "geo", "piper/piper"] {
            assert!(!kept.join(name).exists(), "{name} did not move");
        }

        // A copy with the recordings brings back a lost one and leaves the later ones alone.
        fs::remove_dir_all(&kept).unwrap();
        fs::remove_dir_all(site.join("recordings/1700000009999")).unwrap();
        write(true);
        put("recordings/1700000009999/part-00000.mp4", b"second");
        put("recordings/1700000000000/part-00000.mp4", b"damaged");
        let kept = import(&site, &archive).unwrap().kept.unwrap();
        for (name, data) in &stay[..2] {
            assert_eq!(fs::read(site.join(name)).unwrap(), *data, "{name}");
        }
        assert_eq!(
            fs::read(kept.join("recordings/1700000000000/part-00000.mp4")).unwrap(),
            b"damaged"
        );
        fs::remove_dir_all(archive.parent().unwrap()).unwrap();
        fs::remove_dir_all(site).unwrap();
    }

    #[test]
    fn an_import_that_fails_halfway_puts_everything_back() {
        let data = folder("undo");
        fs::write(data.join("one"), b"1").unwrap();
        fs::create_dir(data.join("two")).unwrap();
        fs::write(data.join("two/file"), b"2").unwrap();
        let unpacked = data.join(UNPACKING);
        fs::create_dir(&unpacked).unwrap();
        fs::write(unpacked.join("one"), b"new").unwrap();
        let kept = data.join(format!("{KEPT_ASIDE}1"));
        let mut steps = Steps::default();
        step_aside(&data, &kept, &|_| true, &mut steps).unwrap();
        put_in_place(&unpacked, &data, &mut steps).unwrap();
        assert_eq!(fs::read(data.join("one")).unwrap(), b"new");
        assert_eq!(fs::read(kept.join("two/file")).unwrap(), b"2");
        // A copy that failed before its file appeared.
        steps.0.push(Step::Copied(data.join("never")));
        steps.undo().unwrap();
        assert_eq!(fs::read(data.join("one")).unwrap(), b"1");
        assert_eq!(fs::read(data.join("two/file")).unwrap(), b"2");
        assert!(!kept.exists());
        fs::remove_dir_all(data).unwrap();
    }

    /// Recordings are often on a disk of their own, whose folder cannot be renamed.
    #[test]
    fn a_folder_with_its_own_disk_is_filled_in_place() {
        let old = old_site();
        fs::create_dir_all(old.join("recordings/1700000000000")).unwrap();
        fs::write(old.join("recordings/1700000000000/part-00000.mp4"), b"new").unwrap();
        let archive = old.join("move.tar");
        export(&old, &archive);
        let new = folder("mounted");
        let disk = new.join("recordings");
        fs::create_dir(&disk).unwrap();
        let mounted = std::process::Command::new("mount")
            .args(["-t", "tmpfs", "none"])
            .arg(&disk)
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !mounted {
            eprintln!("no permission to mount a disk here; skipped");
            return;
        }
        fs::create_dir(disk.join("1600000000000")).unwrap();
        fs::write(disk.join("1600000000000/part-00000.mp4"), b"old").unwrap();
        fs::write(new.join("secret.key"), [1_u8; 32]).unwrap();
        let result = import(&new, &archive);
        let read = |path: PathBuf| fs::read(path).unwrap_or_default();
        let arrived = read(disk.join("1700000000000/part-00000.mp4"));
        let kept = result.as_ref().ok().and_then(|done| done.kept.clone());
        let name = kept
            .as_ref()
            .and_then(|kept| kept.file_name())
            .unwrap_or_default();
        let aside = read(disk.join(name).join("1600000000000/part-00000.mp4"));
        let unmounted = std::process::Command::new("umount").arg(&disk).status();
        assert!(unmounted.unwrap().success());
        result.unwrap();
        assert_eq!(
            (arrived.as_slice(), aside.as_slice()),
            (&b"new"[..], &b"old"[..])
        );
        assert_eq!(fs::read(new.join("secret.key")).unwrap(), [7_u8; 32]);
        assert_eq!(
            fs::read(kept.unwrap().join("secret.key")).unwrap(),
            [1_u8; 32]
        );
        for path in [old, new] {
            fs::remove_dir_all(path).unwrap();
        }
    }
}
