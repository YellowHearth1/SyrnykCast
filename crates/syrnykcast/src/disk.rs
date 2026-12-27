//! Free space on the disk that holds the site's data, so the streamer sees whether the limits they
//! set can fit (the limits grow with a bigger server).

use std::path::Path;

/// Bytes an ordinary process may still write where `path` lives, or `None` when the system does
/// not say.
#[must_use]
pub fn free_bytes(path: &Path) -> Option<u64> {
    let stats = rustix::fs::statvfs(path).ok()?;
    Some(stats.f_bavail.saturating_mul(stats.f_frsize))
}

/// Size of the disk that holds `path`, or `None` when the system does not say.
#[must_use]
pub fn total_bytes(path: &Path) -> Option<u64> {
    let stats = rustix::fs::statvfs(path).ok()?;
    Some(stats.f_blocks.saturating_mul(stats.f_frsize))
}

/// Free space that uploads leave alone. On a full disk the database can write nothing, so the chat,
/// sign-ins and donations would stop too.
const KEPT_FREE_BYTES: u64 = 512 * 1024 * 1024;
/// Why an upload is refused on such a disk; the text is for the person uploading.
pub const ALMOST_FULL: &str = "На диску сервера майже немає місця, тож нові файли поки не приймаються. Скажіть про це власникові каналу.";

/// Whether the disk that holds `path` has only the space left that uploads must not take. Unknown
/// free space refuses nothing.
#[must_use]
pub fn almost_full(path: &Path) -> bool {
    free_bytes(path).is_some_and(|free| free < KEPT_FREE_BYTES)
}

/// Bytes written by one speed test: big enough to pass the drive's own cache, small enough for a
/// slow USB 2 stick (about 6 s at 5 MB/s).
const SPEED_TEST_BYTES: usize = 32 * 1024 * 1024;
/// Below this the disk slows the site down (requirement В-506): USB 2 sticks and slow network
/// shares, while hard disks give about 100 MB/s and SSDs several hundred.
pub const SLOW_MB_PER_S: f64 = 20.0;

/// How fast the disk under `dir` really writes, in megabytes per second: a test file is written,
/// forced onto the disk and removed. Blocks for up to several seconds.
///
/// # Errors
/// Fails when the file cannot be written.
pub fn write_speed(dir: &Path) -> std::io::Result<f64> {
    use std::io::Write;
    let path = dir.join(format!(".speed-test-{}", std::process::id()));
    let chunk = vec![0x5a_u8; 1024 * 1024];
    let started = std::time::Instant::now();
    let result = (|| {
        let mut file = std::fs::File::create(&path)?;
        for _ in 0..SPEED_TEST_BYTES / chunk.len() {
            file.write_all(&chunk)?;
        }
        file.sync_all()
    })();
    let seconds = started.elapsed().as_secs_f64().max(0.001);
    let _ = std::fs::remove_file(&path);
    result?;
    #[expect(clippy::cast_precision_loss, reason = "32 MiB is exact in f64")]
    let megabytes = SPEED_TEST_BYTES as f64 / 1_000_000.0;
    Ok(megabytes / seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_disk_writes_and_the_test_file_is_gone() {
        let dir = std::env::temp_dir().join(format!("syrnyk-disk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let speed = write_speed(&dir).unwrap();
        assert!(speed > 0.0, "{speed}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        assert!(total_bytes(&dir).is_some_and(|total| total >= free_bytes(&dir).unwrap_or(0)));
        std::fs::remove_dir(&dir).unwrap();
        assert!(write_speed(Path::new("/no/such/folder")).is_err());
    }

    #[test]
    fn the_temporary_folder_has_some_free_space() {
        assert!(free_bytes(&std::env::temp_dir()).is_some_and(|bytes| bytes > 0));
        assert_eq!(free_bytes(Path::new("/no/such/folder")), None);
    }
}
