//! Safeguard for a data folder on a separate disk (requirement В-506).
//!
//! When such a disk is not mounted, its mount point is just an empty folder on the system disk.
//! The server would then quietly start an empty site there and fill the system disk, and the real
//! data would look lost. So before anything touches the data folder the server checks that the
//! disk holding it is really mounted and otherwise refuses to start with a plain explanation.
//!
//! Only two cases are judged, both without false alarms: a mount point listed in `/etc/fstab`,
//! and the folders where desktops mount removable disks (`/run/media/<user>/<disk>`,
//! `/media/<user>/<disk>`, `/media/<disk>`). In a container `/etc/fstab` is empty, so nothing
//! changes there.
//!
//! A data folder on a network share (NFS, Samba, sshfs and the like) is refused too: the site's
//! database, pictures included, is SQLite in WAL mode, which needs memory shared on one computer
//! and breaks over a network file system (<https://sqlite.org/wal.html>, «WAL does not work over a
//! network filesystem»). A separate encoder computer (requirement В-509) keeps its data folder on
//! its own disk; a network share serves for backups.

use crate::system_files::{self, SystemFile};
use std::path::{Component, Path, PathBuf};

/// Decodes the octal escapes that `fstab` and `mountinfo` use for spaces and tabs (`\040`).
fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let octal = bytes.get(index + 1..index + 4).filter(|digits| {
            bytes[index] == b'\\' && digits.iter().all(|digit| (b'0'..=b'7').contains(digit))
        });
        if let Some(digits) = octal {
            let value = digits
                .iter()
                .fold(0_u32, |value, digit| value * 8 + u32::from(digit - b'0'));
            out.push(u8::try_from(value).unwrap_or(b'?'));
            index += 4;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Mount points listed in `/etc/fstab`, without swap and pseudo entries.
#[must_use]
pub fn fstab_mount_points(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let _device = fields.next()?;
            let point = unescape(fields.next()?);
            point.starts_with('/').then(|| PathBuf::from(point))
        })
        .collect()
}

/// Mount points that are mounted now, from `/proc/self/mountinfo` (the fifth field).
#[must_use]
pub fn mounted_points(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| line.split_whitespace().nth(4))
        .map(|point| PathBuf::from(unescape(point)))
        .collect()
}

/// File system types reached over the network. FUSE mounts are named `fuse.<program>`; only
/// the programs that reach other computers are listed, so a local NTFS disk through ntfs-3g
/// (`fuseblk`) is not mistaken for one.
const NETWORK_FILE_SYSTEMS: [&str; 17] = [
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "9p",
    "ceph",
    "glusterfs",
    "afs",
    "davfs",
    "fuse.sshfs",
    "fuse.rclone",
    "fuse.s3fs",
    "fuse.gcsfuse",
    "fuse.glusterfs",
    "fuse.davfs",
    "fuse.curlftpfs",
];

/// Whether a file system type from `mountinfo` is reached over the network.
#[must_use]
pub fn is_network_file_system(kind: &str) -> bool {
    NETWORK_FILE_SYSTEMS.contains(&kind)
}

/// The file system type that holds `path`, from `/proc/self/mountinfo`: the deepest mount point
/// that contains it, and its type (the first field after ` - `).
#[must_use]
pub fn file_system_of(path: &Path, mountinfo: &str) -> Option<(PathBuf, String)> {
    let path = plain(path);
    mountinfo
        .lines()
        .filter_map(|line| {
            let point = plain(Path::new(&unescape(line.split_whitespace().nth(4)?)));
            let (_, after) = line.split_once(" - ")?;
            let kind = after.split_whitespace().next()?.to_owned();
            path.starts_with(&point).then_some((point, kind))
        })
        // Later lines mount over earlier ones at the same point.
        .enumerate()
        .max_by_key(|(order, (point, _))| (point.components().count(), *order))
        .map(|(_, found)| found)
}

/// Makes a path absolute and plain (`.` and `..` resolved by name), without touching the disk:
/// the folder may not exist yet.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::from("/");
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::ParentDir => {
                out.pop();
            }
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    out
}

/// For a path where desktops mount removable disks: the folder the disk is mounted inside
/// (`/run/media/<user>` or `/media`) and the likely mount point, for the explanation.
fn removable_area(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let names: Vec<String> = path
        .components()
        .skip(1)
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let (area, guess) = match names.as_slice() {
        // /run/media/<user>/<disk>/…
        [run, media, _, _, ..] if run == "run" && media == "media" => (3, 4),
        // /media/<user>/<disk>/… on Debian and Ubuntu, /media/<disk>/… elsewhere.
        [media, _, _, ..] if media == "media" => (1, 3),
        [media, _] if media == "media" => (1, 2),
        _ => return None,
    };
    let join = |count: usize| {
        names[..count]
            .iter()
            .fold(PathBuf::from("/"), |path, name| path.join(name))
    };
    Some((join(area), join(guess)))
}

/// The mount point that should hold the data folder but is not mounted now, if any.
#[must_use]
pub fn unmounted_disk(data_dir: &Path, fstab: &[PathBuf], mounted: &[PathBuf]) -> Option<PathBuf> {
    let data_dir = plain(data_dir);
    let is_mounted = |point: &Path| mounted.iter().any(|mounted| plain(mounted) == point);
    // The deepest fstab entry that holds the data folder is the disk it lives on.
    let listed = fstab
        .iter()
        .map(|point| plain(point))
        .filter(|point| point != Path::new("/") && data_dir.starts_with(point))
        .max_by_key(|point| point.components().count());
    if let Some(point) = listed {
        return (!is_mounted(&point)).then_some(point);
    }
    if let Some((area, point)) = removable_area(&data_dir) {
        // Any disk mounted inside that folder and holding the data folder counts.
        let mounted_here = mounted.iter().map(|mounted| plain(mounted)).any(|mounted| {
            mounted != area && mounted.starts_with(&area) && data_dir.starts_with(&mounted)
        });
        return (!mounted_here).then_some(point);
    }
    None
}

/// Refuses to go on when the disk that holds the data folder is not mounted.
///
/// # Errors
/// Explains in plain words which disk is missing and how to mount it.
pub fn check_data_disk(data_dir: &Path) -> Result<(), String> {
    let fstab = system_files::read(SystemFile::Fstab).unwrap_or_default();
    // Without mountinfo nothing can be judged, so nothing is refused.
    let Some(mountinfo) = system_files::read(SystemFile::MountInfo) else {
        return Ok(());
    };
    let absolute = if data_dir.is_absolute() {
        data_dir.to_owned()
    } else {
        std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join(data_dir)
    };
    if let Some((point, kind)) = file_system_of(&absolute, &mountinfo)
        && is_network_file_system(&kind)
    {
        return Err(format!(
            "Тека даних {} лежить на мережевому диску {} ({kind}). База сайту (разом з емоджі, \
             наліпками й налаштуваннями) — це SQLite у режимі WAL, а він потребує спільної пам'яті \
             на одному комп'ютері й на мережевому диску може зіпсуватися. Тримайте теку даних на \
             власному диску комп'ютера, де працює сервер, а мережевий диск використовуйте для \
             резервних копій (docs/guide/backup.md).",
            absolute.display(),
            point.display()
        ));
    }
    match unmounted_disk(
        &absolute,
        &fstab_mount_points(&fstab),
        &mounted_points(&mountinfo),
    ) {
        None => Ok(()),
        Some(point) => Err(format!(
            "Тека даних {} лежить на окремому диску {}, але цей диск зараз не підключено. \
             Сервер не запускається, щоб не почати порожній сайт на системному диску й не \
             заповнити його. Підключіть диск (наприклад, командою «sudo mount {}» або кнопкою \
             диска у файловому менеджері) і запустіть сервер знову.",
            absolute.display(),
            point.display(),
            point.display()
        )),
    }
}

/// The disk that should hold `folder` but is not mounted now, read from this computer's
/// `/etc/fstab` and mounts; `None` when it is there or nothing can be judged. Unlike the data
/// folder, a network share is fine here: kept clips are plain files (В-143).
#[must_use]
pub fn missing_disk(folder: &Path) -> Option<PathBuf> {
    let fstab = system_files::read(SystemFile::Fstab).unwrap_or_default();
    let mountinfo = system_files::read(SystemFile::MountInfo)?;
    unmounted_disk(
        folder,
        &fstab_mount_points(&fstab),
        &mounted_points(&mountinfo),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FSTAB: &str = "# /etc/fstab\n\
        UUID=1111 / ext4 rw,relatime 0 1\n\
        UUID=2222 /home ext4 rw 0 2\n\
        UUID=3333 /srv/stream\\040disk ext4 rw,nofail 0 2\n\
        UUID=4444 none swap defaults 0 0\n\
        //nas.example.ua/video /mnt/nas cifs noauto 0 0\n";

    fn mountinfo(points: &[&str]) -> Vec<PathBuf> {
        let text: String = points
            .iter()
            .map(|point| format!("36 35 98:0 / {point} rw,noatime master:1 - ext4 /dev/x rw\n"))
            .collect();
        mounted_points(&text)
    }

    #[test]
    fn fstab_points_skip_swap_and_comments_and_decode_spaces() {
        assert_eq!(
            fstab_mount_points(FSTAB),
            ["/", "/home", "/srv/stream disk", "/mnt/nas"]
                .map(PathBuf::from)
                .to_vec()
        );
        assert_eq!(
            mounted_points("36 35 98:0 / /mnt/my\\040disk rw - ext4 /dev/x rw\n"),
            vec![PathBuf::from("/mnt/my disk")]
        );
    }

    #[test]
    fn a_listed_disk_that_is_not_mounted_stops_the_server() {
        let fstab = fstab_mount_points(FSTAB);
        let data = Path::new("/srv/stream disk/syrnykcast");
        assert_eq!(
            unmounted_disk(data, &fstab, &mountinfo(&["/", "/home"])),
            Some(PathBuf::from("/srv/stream disk"))
        );
        assert_eq!(
            unmounted_disk(data, &fstab, &mountinfo(&["/", "/srv/stream\\040disk"])),
            None
        );
        // A network disk mounted by hand.
        assert_eq!(
            unmounted_disk(Path::new("/mnt/nas/site"), &fstab, &mountinfo(&["/"])),
            Some(PathBuf::from("/mnt/nas"))
        );
        // The system disk and folders on it are never judged.
        assert_eq!(
            unmounted_disk(Path::new("/var/lib/syrnykcast"), &fstab, &mountinfo(&["/"])),
            None
        );
        assert_eq!(
            unmounted_disk(
                Path::new("/home/user/site/../site"),
                &fstab,
                &mountinfo(&["/"])
            ),
            Some(PathBuf::from("/home"))
        );
    }

    #[test]
    fn removable_disks_must_be_mounted_where_desktops_put_them() {
        let none: Vec<PathBuf> = Vec::new();
        let data = Path::new("/run/media/olena/Stream/syrnykcast");
        assert_eq!(
            unmounted_disk(data, &none, &mountinfo(&["/", "/run"])),
            Some(PathBuf::from("/run/media/olena/Stream"))
        );
        assert_eq!(
            unmounted_disk(
                data,
                &none,
                &mountinfo(&["/", "/run", "/run/media/olena/Stream"])
            ),
            None
        );
        assert_eq!(
            unmounted_disk(
                Path::new("/media/olena/Stream/site"),
                &none,
                &mountinfo(&["/"])
            ),
            Some(PathBuf::from("/media/olena/Stream"))
        );
        assert_eq!(
            unmounted_disk(
                Path::new("/media/Stream"),
                &none,
                &mountinfo(&["/", "/media/Stream"])
            ),
            None
        );
        assert_eq!(
            unmounted_disk(
                Path::new("/media/Stream/site"),
                &none,
                &mountinfo(&["/", "/media/Stream"])
            ),
            None
        );
        // Elsewhere without fstab nothing is known, so nothing is refused.
        assert_eq!(
            unmounted_disk(Path::new("/mnt/data/site"), &none, &mountinfo(&["/"])),
            None
        );
    }
    #[test]
    fn a_data_folder_on_a_network_share_is_recognised() {
        let text = "22 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw\n\
            40 22 0:38 / /mnt/nas rw,relatime shared:20 - nfs4 nas.example.ua:/video rw,vers=4.2\n\
            41 22 0:39 / /mnt/smb\\040share rw shared:21 - cifs //nas.example.ua/share rw\n\
            42 22 0:40 / /home/olena/remote rw,nosuid shared:22 - fuse.sshfs olena@192.168.1.10: rw\n\
            43 22 8:17 / /run/media/olena/Windows rw shared:23 - fuseblk /dev/sdb1 rw\n\
            44 40 259:3 / /mnt/nas/local rw shared:24 - ext4 /dev/nvme0n1p3 rw\n";
        let kind = |path: &str| file_system_of(Path::new(path), text).map(|(_, kind)| kind);
        assert_eq!(kind("/var/lib/syrnykcast").as_deref(), Some("ext4"));
        assert_eq!(kind("/mnt/nas/site").as_deref(), Some("nfs4"));
        assert_eq!(kind("/mnt/smb share/site").as_deref(), Some("cifs"));
        assert_eq!(
            kind("/home/olena/remote/data").as_deref(),
            Some("fuse.sshfs")
        );
        // A local disk mounted inside the share is the deepest mount, so it counts.
        assert_eq!(kind("/mnt/nas/local/site").as_deref(), Some("ext4"));
        for network in ["nfs4", "cifs", "fuse.sshfs", "9p"] {
            assert!(is_network_file_system(network), "{network}");
        }
        // A Windows disk through ntfs-3g is local.
        for local in [
            "ext4", "btrfs", "xfs", "fuseblk", "fuse", "tmpfs", "overlay",
        ] {
            assert!(!is_network_file_system(local), "{local}");
        }
        let (point, _) = file_system_of(Path::new("/mnt/nas/site"), text).unwrap();
        assert_eq!(point, PathBuf::from("/mnt/nas"));
    }
}
