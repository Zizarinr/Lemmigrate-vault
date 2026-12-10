//! SHA-256 helpers used to fingerprint captured files and to verify them again
//! on restore.
//!
//! Everything here streams in fixed-size chunks so that hashing a multi-gigabyte
//! user folder never loads a whole file into memory, and cooperative cancellation
//! is checked between 64 KiB chunks.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{Result, ResultExt as _};
use crate::progress::CancelToken;

/// Size of the streaming read buffer (64 KiB).
const CHUNK_SIZE: usize = 64 * 1024;

/// Length of a hex-encoded SHA-256 digest.
pub const DIGEST_HEX_LEN: usize = 64;

/// Hashes an in-memory buffer and returns a lowercase hex SHA-256 digest.
///
/// # Examples
///
/// ```
/// use lemmigrate_core::hasher::hash_bytes;
///
/// assert_eq!(
///     hash_bytes(b"abc"),
///     "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
/// );
/// ```
#[must_use]
pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    to_hex(&hasher.finalize())
}

/// Hashes everything `reader` yields until EOF.
///
/// # Errors
///
/// Returns an error if reading from `reader` fails.
pub fn hash_reader<R: Read>(reader: R) -> Result<String> {
    hash_reader_with_cancel(reader, &CancelToken::new())
}

/// Hashes everything `reader` yields until EOF, checking `cancel` between chunks.
///
/// # Errors
///
/// Returns [`crate::Error::Cancelled`] if `cancel` is triggered, or an I/O error
/// if reading from `reader` fails.
pub fn hash_reader_with_cancel<R: Read>(mut reader: R, cancel: &CancelToken) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK_SIZE];

    loop {
        cancel.check()?;
        let read = reader
            .read(&mut buffer)
            .context("failed to read input while hashing")?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }

    Ok(to_hex(&hasher.finalize()))
}

/// Hashes a file on disk in streaming 64 KiB chunks.
///
/// # Errors
///
/// Returns an error if `path` cannot be opened or read.
pub fn hash_file(path: &Path) -> Result<String> {
    hash_file_with_cancel(path, &CancelToken::new())
}

/// Hashes a file on disk in streaming 64 KiB chunks, aborting promptly if
/// `cancel` is triggered mid-file.
///
/// # Errors
///
/// Returns [`crate::Error::Cancelled`] if `cancel` is triggered, or an I/O error
/// if `path` cannot be opened or read.
pub fn hash_file_with_cancel(path: &Path, cancel: &CancelToken) -> Result<String> {
    cancel.check()?;
    let file = File::open(path)
        .with_context(|| format!("failed to open `{}` for hashing", path.display()))?;

    let result = hash_reader_with_cancel(BufReader::with_capacity(CHUNK_SIZE, file), cancel);
    match result {
        Err(err) if err.is_cancelled() => Err(err),
        other => other.with_context(|| format!("failed to hash `{}`", path.display())),
    }
}

/// Returns `true` when the file on disk hashes to `expected`.
///
/// The comparison is ASCII case-insensitive so manifests written by external
/// tools using uppercase hex still verify.
///
/// # Errors
///
/// Returns an error if `path` cannot be opened or read.
pub fn file_matches(path: &Path, expected: &str) -> Result<bool> {
    Ok(hash_file(path)?.eq_ignore_ascii_case(expected))
}

/// Cheap shape check for a SHA-256 hex digest read from an untrusted manifest.
///
/// # Examples
///
/// ```
/// use lemmigrate_core::hasher::is_valid_digest;
///
/// assert!(is_valid_digest(
///     "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
/// ));
/// assert!(!is_valid_digest("not-a-sha256"));
/// ```
#[must_use]
pub fn is_valid_digest(value: &str) -> bool {
    value.len() == DIGEST_HEX_LEN && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";

    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Cursor;

    /// NIST test vectors for SHA-256.
    const EMPTY_DIGEST: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const ABC_DIGEST: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn hashes_empty_input() {
        assert_eq!(hash_bytes(b""), EMPTY_DIGEST);
    }

    #[test]
    fn hashes_known_vector() {
        assert_eq!(hash_bytes(b"abc"), ABC_DIGEST);
    }

    #[test]
    fn digest_is_lowercase_hex_of_expected_length() {
        let digest = hash_bytes(b"lemmigrate");

        assert_eq!(digest.len(), DIGEST_HEX_LEN);
        assert!(
            digest
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    #[test]
    fn reader_and_bytes_agree_across_chunk_boundaries() {
        // Larger than CHUNK_SIZE so the streaming loop runs several iterations.
        let payload: Vec<u8> = (0..CHUNK_SIZE * 3 + 7)
            .map(|i| u8::try_from(i % 251).unwrap())
            .collect();

        assert_eq!(
            hash_reader(Cursor::new(&payload)).unwrap(),
            hash_bytes(&payload)
        );
    }

    #[test]
    fn cancelled_token_aborts_hashing_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, b"abc").unwrap();

        let token = CancelToken::new();
        token.cancel();

        let err = hash_file_with_cancel(&path, &token).unwrap_err();
        assert!(err.is_cancelled());
    }

    #[test]
    fn hashes_file_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, b"abc").unwrap();

        assert_eq!(hash_file(&path).unwrap(), ABC_DIGEST);
    }

    #[test]
    fn hashing_a_missing_file_reports_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gone.txt");

        let error = hash_file(&path).unwrap_err().display_chain();

        assert!(error.contains("gone.txt"), "unexpected error: {error}");
    }

    #[test]
    fn file_matches_is_case_insensitive_and_detects_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, b"abc").unwrap();

        assert!(file_matches(&path, ABC_DIGEST).unwrap());
        assert!(file_matches(&path, &ABC_DIGEST.to_uppercase()).unwrap());

        std::fs::write(&path, b"abcd").unwrap();
        assert!(!file_matches(&path, ABC_DIGEST).unwrap());
    }

    #[test]
    fn validates_digest_shape() {
        assert!(is_valid_digest(EMPTY_DIGEST));
        assert!(is_valid_digest(&EMPTY_DIGEST.to_uppercase()));

        assert!(!is_valid_digest(""));
        assert!(!is_valid_digest(&EMPTY_DIGEST[..63]));
        assert!(!is_valid_digest(&format!("{EMPTY_DIGEST}0")));
        assert!(!is_valid_digest(&"z".repeat(DIGEST_HEX_LEN)));
    }
}
