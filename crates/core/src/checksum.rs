//! File checksums for the Properties dialog, computed in chunks so a long hash can be cancelled and report progress.

use std::{fs::File, io::Read, path::Path};

use md5::Md5;
use sha2::{Digest, Sha256, Sha512};
use thiserror::Error;

use crate::copy_progress::CancelFlag;

const CHUNK: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Algorithm {
    Md5,
    Sha256,
    Sha512,
}

impl Algorithm {
    pub const ALL: [Self; 3] = [Self::Md5, Self::Sha256, Self::Sha512];

    pub fn label(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Sha256 => "SHA-256",
            Self::Sha512 => "SHA-512",
        }
    }
}

#[derive(Debug, Error)]
pub enum ChecksumError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("not a regular file")]
    NotAFile,
    #[error("cancelled")]
    Cancelled,
}

/// Lowercase hex digest of the file at `path`. `progress` gets the bytes hashed so far after every chunk.
pub fn file_digest(
    path: &Path,
    algorithm: Algorithm,
    cancel: &CancelFlag,
    progress: impl FnMut(u64),
) -> Result<String, ChecksumError> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(ChecksumError::NotAFile);
    }
    match algorithm {
        Algorithm::Md5 => digest_with::<Md5>(file, cancel, progress),
        Algorithm::Sha256 => digest_with::<Sha256>(file, cancel, progress),
        Algorithm::Sha512 => digest_with::<Sha512>(file, cancel, progress),
    }
}

pub fn sha256_file(path: &Path, cancel: &CancelFlag) -> Result<String, ChecksumError> {
    file_digest(path, Algorithm::Sha256, cancel, |_| {})
}

fn digest_with<D: Digest>(
    mut file: File,
    cancel: &CancelFlag,
    mut progress: impl FnMut(u64),
) -> Result<String, ChecksumError> {
    let mut hasher = D::new();
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    loop {
        if cancel.is_cancelled() {
            return Err(ChecksumError::Cancelled);
        }
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        hasher.update(buf.get(..n).unwrap_or_default());
        done += n as u64;
        progress(done);
    }
    Ok(to_hex(&hasher.finalize()))
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::scratch_dir;

    #[test]
    fn known_digests_of_abc() {
        let dir = scratch_dir("checksum");
        let path = dir.join("abc");
        std::fs::write(&path, b"abc").unwrap();
        let cancel = CancelFlag::new();
        let digest = |a| file_digest(&path, a, &cancel, |_| {}).unwrap();
        assert_eq!(digest(Algorithm::Md5), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            sha256_file(&path, &cancel).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(digest(Algorithm::Sha512).starts_with("ddaf35a193617aba"));
    }

    #[test]
    fn progress_reaches_the_length_and_cancel_stops() {
        let dir = scratch_dir("checksum");
        let path = dir.join("big");
        std::fs::write(&path, vec![7u8; CHUNK * 2 + 5]).unwrap();
        let cancel = CancelFlag::new();
        let mut last = 0;
        file_digest(&path, Algorithm::Sha256, &cancel, |d| last = d).unwrap();
        assert_eq!(last, (CHUNK * 2 + 5) as u64);

        cancel.cancel();
        assert!(matches!(sha256_file(&path, &cancel), Err(ChecksumError::Cancelled)));
        assert!(matches!(
            sha256_file(&dir, &CancelFlag::new()),
            Err(ChecksumError::NotAFile)
        ));
    }
}
