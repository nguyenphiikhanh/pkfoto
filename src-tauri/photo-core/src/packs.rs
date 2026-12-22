// Content-addressed pack & model loader with SHA-256 verification, size limits,
// atomic persistence, corrupt-cache recovery and post-verify obsolete cache cleanup.

use crate::{
    cleanup::{CleanupReport, clean_app_data_caches},
    real_dir,
};
use sha2::{Digest, Sha256};
use std::{
    fmt, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    InvalidHash,
    InvalidPath,
    TooLarge,
    DigestMismatch,
    FetchFailed(String),
    Io(String),
}

impl fmt::Display for PackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHash => write!(f, "Invalid pack digest format"),
            Self::InvalidPath => write!(f, "Invalid pack cache path"),
            Self::TooLarge => write!(f, "Invalid pack size"),
            Self::DigestMismatch => write!(f, "Invalid pack digest"),
            Self::FetchFailed(msg) => write!(f, "Pack download failed: {msg}"),
            Self::Io(msg) => write!(f, "Pack I/O error: {msg}"),
        }
    }
}

pub fn valid_sha256_hex(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Extract the Tauri application identifier directly from `tauri.conf.json` so `--prepare-packs`
/// can never drift out of sync with the bundle configuration.
pub fn parse_tauri_identifier(tauri_conf: &str) -> Result<&str, PackError> {
    let marker = "\"identifier\"";
    let pos = tauri_conf.find(marker).ok_or(PackError::InvalidPath)?;
    let after = &tauri_conf[pos + marker.len()..];
    let colon = after.find(':').ok_or(PackError::InvalidPath)?;
    let rest = after[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"').ok_or(PackError::InvalidPath)?;
    let end = rest.find('"').ok_or(PackError::InvalidPath)?;
    let id = &rest[..end];
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err(PackError::InvalidPath);
    }
    Ok(id)
}

pub fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn ensure_safe_subdir(app_local_data: &Path, subdir: &str) -> Result<PathBuf, PackError> {
    if subdir.is_empty()
        || subdir.contains("..")
        || subdir.contains('\\')
        || subdir.starts_with('/')
    {
        return Err(PackError::InvalidPath);
    }
    let dir = app_local_data.join(subdir);
    fs::create_dir_all(&dir).map_err(|e| PackError::Io(e.to_string()))?;
    real_dir(&dir).map_err(|_| PackError::InvalidPath)?;
    Ok(dir)
}

/// Read an already-cached pack if it exists, fits within `max_bytes` and matches `expected_hash`.
/// Returns `Ok(None)` when the file is absent or corrupted so the caller can safely re-download.
pub fn try_read_cached_pack(
    app_local_data: &Path,
    subdir: &str,
    expected_hash: &str,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, PackError> {
    if !valid_sha256_hex(expected_hash) {
        return Err(PackError::InvalidHash);
    }
    let dir = ensure_safe_subdir(app_local_data, subdir)?;
    let path = dir.join(expected_hash);
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(PackError::Io(e.to_string())),
    };
    let mut data = Vec::new();
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| PackError::Io(e.to_string()))?;
    if data.len() > max_bytes {
        return Ok(None);
    }
    if sha256_hex(&data) == expected_hash {
        Ok(Some(data))
    } else {
        Ok(None)
    }
}

/// Streaming, size-bounded, SHA-256 verified atomic writer for downloadable packs and models.
/// If dropped before `finish_and_persist` (e.g. network drop or size overflow), the temp file is deleted.
pub struct PackWriter {
    tmp: NamedTempFile,
    hasher: Sha256,
    written: usize,
    max_bytes: usize,
    dest_path: PathBuf,
}

impl PackWriter {
    pub fn create(
        app_local_data: &Path,
        subdir: &str,
        expected_hash: &str,
        max_bytes: usize,
    ) -> Result<Self, PackError> {
        if !valid_sha256_hex(expected_hash) {
            return Err(PackError::InvalidHash);
        }
        let dir = ensure_safe_subdir(app_local_data, subdir)?;
        let tmp = NamedTempFile::new_in(&dir).map_err(|e| PackError::Io(e.to_string()))?;
        Ok(Self {
            tmp,
            hasher: Sha256::new(),
            written: 0,
            max_bytes,
            dest_path: dir.join(expected_hash),
        })
    }

    pub fn write_chunk(&mut self, chunk: &[u8]) -> Result<(), PackError> {
        let next = self.written.saturating_add(chunk.len());
        if next > self.max_bytes {
            return Err(PackError::TooLarge);
        }
        self.tmp
            .write_all(chunk)
            .map_err(|e| PackError::Io(e.to_string()))?;
        self.hasher.update(chunk);
        self.written = next;
        Ok(())
    }

    pub fn finish_and_persist(self, expected_hash: &str) -> Result<PathBuf, PackError> {
        let digest = format!("{:x}", self.hasher.finalize());
        if digest != expected_hash {
            return Err(PackError::DigestMismatch);
        }
        self.tmp
            .as_file()
            .sync_all()
            .map_err(|e| PackError::Io(e.to_string()))?;
        self.tmp
            .persist(&self.dest_path)
            .map_err(|e| PackError::Io(e.error.to_string()))?;
        Ok(self.dest_path)
    }
}

/// Prune obsolete packs, retired model files, updater staging leftovers and empty cache folders
/// only after active required assets are verified on disk.
pub fn finalize_after_verify(
    app_local_data: &Path,
    active_pack_hashes: &[&str],
    active_model_paths: &[&str],
) -> Result<CleanupReport, PackError> {
    clean_app_data_caches(app_local_data, active_pack_hashes, active_model_paths)
        .map_err(PackError::Io)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackOutcome {
    pub bytes: Vec<u8>,
    pub from_cache: bool,
    pub cleaned: CleanupReport,
}

/// Complete cache-verify-fetch-persist-prune pipeline used by both tests and native loaders.
pub fn load_verified_pack<F>(
    app_local_data: &Path,
    subdir: &str,
    expected_hash: &str,
    max_bytes: usize,
    active_pack_hashes: &[&str],
    active_model_paths: &[&str],
    fetch: F,
) -> Result<PackOutcome, PackError>
where
    F: FnOnce(&mut PackWriter) -> Result<(), PackError>,
{
    if let Some(bytes) = try_read_cached_pack(app_local_data, subdir, expected_hash, max_bytes)? {
        let cleaned = finalize_after_verify(app_local_data, active_pack_hashes, active_model_paths)?;
        return Ok(PackOutcome {
            bytes,
            from_cache: true,
            cleaned,
        });
    }

    let mut writer = PackWriter::create(app_local_data, subdir, expected_hash, max_bytes)?;
    fetch(&mut writer)?;
    let path = writer.finish_and_persist(expected_hash)?;
    let bytes = fs::read(&path).map_err(|e| PackError::Io(e.to_string()))?;
    let cleaned = finalize_after_verify(app_local_data, active_pack_hashes, active_model_paths)?;
    Ok(PackOutcome {
        bytes,
        from_cache: false,
        cleaned,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_download_warm_cache_and_post_update_pruning() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let payload = br#"[[[0,1,2]]]"#;
        let hash = sha256_hex(payload);

        // Seed stale pack from previous version and leftover crash temp file.
        fs::create_dir_all(data.join("packs")).unwrap();
        fs::write(data.join("packs/old-pack-v1"), b"obsolete").unwrap();
        fs::write(data.join("packs/.tmp-crash"), b"partial").unwrap();

        // Cold download writes atomically, verifies hash and cleans obsolete files.
        let mut fetches = 0;
        let first = load_verified_pack(data, "packs", &hash, 1024, &[hash.as_str()], &[], |w| {
            fetches += 1;
            w.write_chunk(&payload[..5])?;
            w.write_chunk(&payload[5..])
        })
        .unwrap();
        assert_eq!(fetches, 1);
        assert!(!first.from_cache);
        assert_eq!(first.bytes, payload);
        assert_eq!(first.cleaned.files_removed, 2);
        assert!(!data.join("packs/old-pack-v1").exists());
        assert!(!data.join("packs/.tmp-crash").exists());

        // Second load hits verified cache without invoking fetch.
        let second = load_verified_pack(data, "packs", &hash, 1024, &[hash.as_str()], &[], |_| {
            fetches += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(fetches, 1);
        assert!(second.from_cache);
        assert_eq!(second.bytes, payload);
    }

    #[test]
    fn corrupt_cache_recovers_while_bad_digest_size_overflow_and_network_drop_leave_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let payload = b"verified-color-lut-data";
        let hash = sha256_hex(payload);
        let packs_dir = data.join("packs");
        fs::create_dir_all(&packs_dir).unwrap();

        // 1. Corrupt cache on disk triggers re-download and heals atomically.
        fs::write(packs_dir.join(&hash), b"corrupted-bytes").unwrap();
        let recovered = load_verified_pack(data, "packs", &hash, 1024, &[hash.as_str()], &[], |w| {
            w.write_chunk(payload)
        })
        .unwrap();
        assert!(!recovered.from_cache);
        assert_eq!(recovered.bytes, payload);

        // 2. Bad CDN digest fails without persisting and leaves zero temp files.
        let new_payload = b"new-release-pack";
        let new_hash = sha256_hex(new_payload);
        let bad_digest = load_verified_pack(
            data,
            "packs",
            &new_hash,
            1024,
            &[new_hash.as_str()],
            &[],
            |w| w.write_chunk(b"tampered-from-cdn"),
        );
        assert_eq!(bad_digest, Err(PackError::DigestMismatch));
        assert!(!packs_dir.join(&new_hash).exists());
        // Previously verified pack was NOT deleted because new pack verification failed.
        assert!(packs_dir.join(&hash).is_file());
        assert_eq!(fs::read_dir(&packs_dir).unwrap().count(), 1);

        // 3. Oversized payload aborts early without leaking temp files.
        let too_big = load_verified_pack(
            data,
            "packs",
            &new_hash,
            8,
            &[new_hash.as_str()],
            &[],
            |w| w.write_chunk(b"123456789"),
        );
        assert_eq!(too_big, Err(PackError::TooLarge));
        assert_eq!(fs::read_dir(&packs_dir).unwrap().count(), 1);

        // 4. Interrupted download / network error drops temp file cleanly.
        let dropped = load_verified_pack(
            data,
            "packs",
            &new_hash,
            1024,
            &[new_hash.as_str()],
            &[],
            |w| {
                w.write_chunk(b"partial")?;
                Err(PackError::FetchFailed("connection reset".into()))
            },
        );
        assert!(matches!(dropped, Err(PackError::FetchFailed(_))));
        assert_eq!(fs::read_dir(&packs_dir).unwrap().count(), 1);
    }

    #[test]
    fn platform_model_packs_prune_superseded_versions_on_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let model_v1 = b"skin-retouch-v1-weights";
        let hash_v1 = sha256_hex(model_v1);
        let model_v2 = b"skin-retouch-v2-weights";
        let hash_v2 = sha256_hex(model_v2);

        let keep_v1 = format!("portrait/{hash_v1}");
        load_verified_pack(
            data,
            "models/portrait",
            &hash_v1,
            1024,
            &[],
            &[keep_v1.as_str()],
            |w| w.write_chunk(model_v1),
        )
        .unwrap();
        assert!(data.join("models/portrait").join(&hash_v1).is_file());

        // Upgrade activates v2 and automatically removes v1 weights from disk.
        let keep_v2 = format!("portrait/{hash_v2}");
        let upgraded = load_verified_pack(
            data,
            "models/portrait",
            &hash_v2,
            1024,
            &[],
            &[keep_v2.as_str()],
            |w| w.write_chunk(model_v2),
        )
        .unwrap();
        assert_eq!(upgraded.cleaned.files_removed, 1);
        assert!(!data.join("models/portrait").join(&hash_v1).exists());
        assert!(data.join("models/portrait").join(&hash_v2).is_file());
    }

    #[test]
    fn parse_tauri_identifier_reads_valid_config_and_rejects_traversal() {
        let conf = r#"{ "productName": "PK-Foto", "identifier": "app.pkfoto.desktop" }"#;
        assert_eq!(parse_tauri_identifier(conf).unwrap(), "app.pkfoto.desktop");
        let bad = r#"{ "identifier": "../escape" }"#;
        assert_eq!(parse_tauri_identifier(bad), Err(PackError::InvalidPath));
        let empty = r#"{ "identifier": "" }"#;
        assert_eq!(parse_tauri_identifier(empty), Err(PackError::InvalidPath));
    }
}
