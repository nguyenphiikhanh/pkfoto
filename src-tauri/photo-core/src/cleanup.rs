// Post-update cleanup for PK-Foto managed caches and staging directories.
// Never follows symlinks/reparse points and never touches user data files.

use crate::real_dir;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub files_removed: usize,
    pub dirs_removed: usize,
    pub bytes_reclaimed: u64,
}

impl CleanupReport {
    fn merge(&mut self, other: Self) {
        self.files_removed += other.files_removed;
        self.dirs_removed += other.dirs_removed;
        self.bytes_reclaimed = self.bytes_reclaimed.saturating_add(other.bytes_reclaimed);
    }
}

fn is_link_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn normalize_rel(rel: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for comp in rel.components() {
        let std::path::Component::Normal(os) = comp else {
            return None;
        };
        parts.push(os.to_str()?);
    }
    Some(parts.join("/"))
}

fn prune_recursive(
    root: &Path,
    current: &Path,
    keep: &HashSet<&str>,
    report: &mut CleanupReport,
) -> Result<bool, String> {
    let entries = match fs::read_dir(current) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e.to_string()),
    };

    let mut remaining = 0usize;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path: PathBuf = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };

        // Never follow symlinks or Windows directory junctions/reparse points.
        if is_link_or_reparse(&meta) {
            remaining += 1;
            continue;
        }

        if meta.is_dir() {
            let empty = prune_recursive(root, &path, keep, report)?;
            if empty {
                match fs::remove_dir(&path) {
                    Ok(()) => report.dirs_removed += 1,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => remaining += 1,
                }
            } else {
                remaining += 1;
            }
        } else if meta.is_file() {
            let rel = path.strip_prefix(root).ok().and_then(normalize_rel);
            let should_keep = rel.as_deref().is_some_and(|r| keep.contains(r));
            if should_keep {
                remaining += 1;
            } else {
                let len = meta.len();
                match fs::remove_file(&path) {
                    Ok(()) => {
                        report.files_removed += 1;
                        report.bytes_reclaimed = report.bytes_reclaimed.saturating_add(len);
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => remaining += 1,
                }
            }
        } else {
            remaining += 1;
        }
    }

    Ok(remaining == 0)
}

/// Remove every unreferenced file and empty subdirectory under a PK-Foto managed directory.
/// Only relative paths listed in `keep_relative` (using `/` separators) are retained.
pub fn prune_managed_dir(root: &Path, keep_relative: &HashSet<&str>) -> Result<CleanupReport, String> {
    match fs::symlink_metadata(root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(CleanupReport::default()),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    real_dir(root)?;
    let mut report = CleanupReport::default();
    prune_recursive(root, root, keep_relative, &mut report)?;
    Ok(report)
}

/// Prune all PK-Foto managed cache directories (`packs/`, `models/`, `updates/`) inside
/// `app_local_data` after verifying active assets, removing empty `models/` and `updates/`
/// folders while strictly preserving user data (`license.id`, `photos.json`, WebView data).
pub fn clean_app_data_caches(
    app_local_data: &Path,
    active_pack_hashes: &[&str],
    active_model_paths: &[&str],
) -> Result<CleanupReport, String> {
    match fs::symlink_metadata(app_local_data) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(CleanupReport::default()),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    real_dir(app_local_data)?;

    let mut total = CleanupReport::default();

    let pack_keep: HashSet<&str> = active_pack_hashes.iter().copied().collect();
    total.merge(prune_managed_dir(&app_local_data.join("packs"), &pack_keep)?);

    let models_dir = app_local_data.join("models");
    let model_keep: HashSet<&str> = active_model_paths.iter().copied().collect();
    total.merge(prune_managed_dir(&models_dir, &model_keep)?);
    if model_keep.is_empty() && remove_dir_if_empty(&models_dir)? {
        total.dirs_removed += 1;
    }

    let updates_dir = app_local_data.join("updates");
    let empty_keep: HashSet<&str> = HashSet::new();
    total.merge(prune_managed_dir(&updates_dir, &empty_keep)?);
    if remove_dir_if_empty(&updates_dir)? {
        total.dirs_removed += 1;
    }

    Ok(total)
}

fn remove_dir_if_empty(dir: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
        Ok(meta) if is_link_or_reparse(&meta) || !meta.is_dir() => return Ok(false),
        Ok(_) => {}
    }
    let mut entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
    if entries.next().is_none() {
        match fs::remove_dir(dir) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.to_string()),
        }
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_app_data_removes_stale_packs_models_temp_files_and_empty_dirs_while_keeping_user_data() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();

        // User state and active license files outside managed cache folders must remain untouched.
        fs::write(data.join("license.id"), "active-license-id").unwrap();
        fs::write(data.join("photos.json"), "{\"id\":\"photo.jpg\"}").unwrap();
        fs::create_dir_all(data.join("EBWebView/Default")).unwrap();
        fs::write(data.join("EBWebView/Default/Preferences"), "{}").unwrap();

        // Active and superseded packs + orphaned temp file + nested stale directory.
        let packs = data.join("packs");
        fs::create_dir_all(packs.join("old-subdir/nested")).unwrap();
        fs::write(packs.join("active-hash-v2"), b"active-pack").unwrap();
        fs::write(packs.join("stale-hash-v1"), b"old-pack-bytes").unwrap();
        fs::write(packs.join(".tmp12345"), b"interrupted").unwrap();
        fs::write(packs.join("old-subdir/nested/leftover.json"), b"stale").unwrap();

        // Superseded model files and updater staging leftovers.
        fs::create_dir_all(data.join("models/v1")).unwrap();
        fs::write(data.join("models/v1/old.onnx"), b"model-weights").unwrap();
        fs::create_dir_all(data.join("updates/pending")).unwrap();
        fs::write(data.join("updates/pending/old-setup.exe.part"), b"partial").unwrap();

        let report = clean_app_data_caches(data, &["active-hash-v2"], &[]).unwrap();
        assert_eq!(report.files_removed, 5);
        assert_eq!(report.dirs_removed, 6);
        assert!(report.bytes_reclaimed > 0);

        // Active pack and user data survive intact.
        assert!(packs.join("active-hash-v2").is_file());
        assert!(!packs.join("stale-hash-v1").exists());
        assert!(!packs.join(".tmp12345").exists());
        assert!(!packs.join("old-subdir").exists());
        assert!(!data.join("models").exists());
        assert!(!data.join("updates").exists());
        assert_eq!(fs::read_to_string(data.join("license.id")).unwrap(), "active-license-id");
        assert_eq!(fs::read_to_string(data.join("photos.json")).unwrap(), "{\"id\":\"photo.jpg\"}");
        assert!(data.join("EBWebView/Default/Preferences").is_file());

        // Second run is idempotent with zero removals.
        let second = clean_app_data_caches(data, &["active-hash-v2"], &[]).unwrap();
        assert_eq!(second, CleanupReport::default());
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_never_follows_symlinks_into_external_directories() {
        let external = tempfile::tempdir().unwrap();
        let precious = external.path().join("user-photo.jpg");
        fs::write(&precious, b"do-not-delete").unwrap();

        let app_data = tempfile::tempdir().unwrap();
        let packs = app_data.path().join("packs");
        fs::create_dir_all(&packs).unwrap();
        std::os::unix::fs::symlink(external.path(), packs.join("linked-dir")).unwrap();

        let _ = clean_app_data_caches(app_data.path(), &[], &[]).unwrap();
        assert!(precious.is_file());
    }
}
