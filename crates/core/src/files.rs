use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileHashes {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub md5: String,
}

/// Stream a file once, computing SHA-256 and MD5 together (handles huge files).
pub fn hash_file(path: &Path) -> Result<FileHashes, String> {
    let mut f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut sha = Sha256::new();
    let mut md5 = md5::Context::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        md5.consume(&buf[..n]);
        size += n as u64;
    }
    Ok(FileHashes {
        path: path.display().to_string(),
        size,
        sha256: format!("{:x}", sha.finalize()),
        md5: format!("{:x}", md5.compute()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn known_hashes() {
        let p = std::env::temp_dir().join("itk_hash_test.txt");
        File::create(&p).unwrap().write_all(b"abc").unwrap();
        let h = hash_file(&p).unwrap();
        assert_eq!(h.size, 3);
        assert_eq!(h.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            h.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn missing_file() {
        assert!(hash_file(Path::new("/definitely/not/here")).is_err());
    }
}
