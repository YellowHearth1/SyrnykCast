//! A ZIP archive without compression, for downloading a sticker pack (В-530):
//! the pictures are PNG, GIF or WebP, already compressed, so storing them as they are keeps the
//! archive small and the code short. The layout follows PKWARE's APPNOTE.TXT, version 2.0 fields
//! only, with UTF-8 names (general purpose bit 11).

/// CRC-32 as ZIP uses it: polynomial 0xEDB88320, reflected, start and end inverted.
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xedb8_8320
            };
        }
    }
    !crc
}

/// Puts the files into one archive, names as given. Files and the archive stay far below 4 GiB.
#[must_use]
pub fn stored(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, data) in files {
        let offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let crc = crc32(data);
        let size = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
        let common = |head: &mut Vec<u8>| {
            head.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
            head.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
            head.extend_from_slice(&0u16.to_le_bytes()); // stored
            head.extend_from_slice(&0u16.to_le_bytes()); // time
            head.extend_from_slice(&0x21u16.to_le_bytes()); // date 1980-01-01
            head.extend_from_slice(&crc.to_le_bytes());
            head.extend_from_slice(&size.to_le_bytes());
            head.extend_from_slice(&size.to_le_bytes());
            head.extend_from_slice(&name_len.to_le_bytes());
            head.extend_from_slice(&0u16.to_le_bytes()); // extra field
        };
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        common(&mut out);
        out.extend_from_slice(&name_bytes[..usize::from(name_len)]);
        out.extend_from_slice(data);
        directory.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        directory.extend_from_slice(&20u16.to_le_bytes()); // made by: 2.0
        common(&mut directory);
        directory.extend_from_slice(&0u16.to_le_bytes()); // comment
        directory.extend_from_slice(&0u16.to_le_bytes()); // disk
        directory.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        directory.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(&name_bytes[..usize::from(name_len)]);
    }
    let directory_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
    let count = u16::try_from(files.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&directory);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(
        &u32::try_from(directory.len())
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
    out.extend_from_slice(&directory_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn crc_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    /// Python's own zipfile reads the archive back, names in Ukrainian included. Skipped without
    /// Python.
    #[test]
    fn a_real_unzipper_reads_every_file_back() {
        let files = vec![
            ("котик.webp".to_owned(), vec![1, 2, 3, 4]),
            ("kit_2.gif".to_owned(), b"GIF89a....".to_vec()),
            ("empty.png".to_owned(), Vec::new()),
        ];
        let archive = stored(&files);
        let path = std::env::temp_dir().join(format!("syrnyk-zip-{}.zip", std::process::id()));
        std::fs::write(&path, &archive).unwrap();
        let script = "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; print('|'.join(f'{i.filename}:{len(z.read(i))}' for i in z.infolist()))";
        let Ok(output) = Command::new("python3")
            .args(["-I", "-c", script])
            .arg(&path)
            .output()
        else {
            let _ = std::fs::remove_file(&path);
            return;
        };
        let _ = std::fs::remove_file(&path);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "котик.webp:4|kit_2.gif:10|empty.png:0"
        );
    }
}
