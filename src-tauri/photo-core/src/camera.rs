// Cross-platform tethered shooting session manager and SDK adapter boundary.
// Supports immediate hot-folder tethered capture on Windows/macOS and defines a clean trait
// for vendor SDK integrations (Canon EDSDK on Windows, ImageCaptureCore / EDSDK on macOS).

use crate::{names, real_dir};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

const SUPPORTED_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff", "dng", "arw", "cr2", "cr3", "nef", "orf",
    "rw2", "raf", "srw",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraBackendKind {
    HotFolder,
    CanonEdsdk,
    MacImageCapture,
}

impl CameraBackendKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HotFolder => "hot_folder",
            Self::CanonEdsdk => "canon_edsdk",
            Self::MacImageCapture => "mac_image_capture",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TetherSettings {
    pub watch_dir: PathBuf,
    pub auto_import: bool,
    pub apply_active_preset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedPhoto {
    pub path: PathBuf,
    pub file_name: String,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraState {
    Disconnected,
    Connected {
        device_name: String,
        backend: CameraBackendKind,
        settings: TetherSettings,
    },
}

/// Native SDK adapter trait for future Canon EDSDK / macOS ImageCaptureCore implementations.
pub trait CameraSdkAdapter: Send + Sync {
    fn kind(&self) -> CameraBackendKind;
    fn list_devices(&self) -> Result<Vec<String>, String>;
    fn connect(&mut self, device_name: &str, save_dir: &Path) -> Result<(), String>;
    fn disconnect(&mut self) -> Result<(), String>;
}

pub struct CameraSessionManager {
    state: CameraState,
    seen: HashSet<PathBuf>,
}

impl Default for CameraSessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraSessionManager {
    pub fn new() -> Self {
        Self {
            state: CameraState::Disconnected,
            seen: HashSet::new(),
        }
    }

    pub fn state(&self) -> &CameraState {
        &self.state
    }

    /// Connect to a tethered hot-folder capture directory. Pre-existing files are recorded
    /// so only newly captured photos are emitted on subsequent polls.
    pub fn connect_hot_folder(
        &mut self,
        device_name: String,
        settings: TetherSettings,
    ) -> Result<(), String> {
        real_dir(&settings.watch_dir)?;
        let mut initial_seen = HashSet::new();
        for entry in fs::read_dir(&settings.watch_dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            initial_seen.insert(entry.path());
        }
        self.seen = initial_seen;
        self.state = CameraState::Connected {
            device_name: if device_name.trim().is_empty() {
                "Hot-folder tether".into()
            } else {
                device_name.trim().to_owned()
            },
            backend: CameraBackendKind::HotFolder,
            settings,
        };
        Ok(())
    }

    pub fn update_settings(&mut self, auto_import: bool, apply_active_preset: bool) -> Result<(), String> {
        match &mut self.state {
            CameraState::Connected { settings, .. } => {
                settings.auto_import = auto_import;
                settings.apply_active_preset = apply_active_preset;
                Ok(())
            }
            CameraState::Disconnected => Err("Camera is not connected".into()),
        }
    }

    pub fn disconnect(&mut self) {
        self.state = CameraState::Disconnected;
        self.seen.clear();
    }

    /// Scan the watched capture folder for newly completed photos without following symlinks.
    pub fn poll_new_captures(&mut self) -> Result<Vec<CapturedPhoto>, String> {
        let watch_dir = match &self.state {
            CameraState::Connected { settings, .. } => settings.watch_dir.clone(),
            CameraState::Disconnected => return Ok(Vec::new()),
        };
        real_dir(&watch_dir)?;

        let mut captures = Vec::new();
        for entry in fs::read_dir(&watch_dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if self.seen.contains(&path) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() || meta.len() == 0 {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            // Ignore hidden/temp in-progress transfer files.
            if file_name.starts_with('.') {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !SUPPORTED_EXTS.contains(&ext.as_str()) {
                continue;
            }
            if names::safe_name(names::stem(file_name)).is_err() {
                continue;
            }
            let file_name = file_name.to_owned();
            self.seen.insert(path.clone());
            captures.push(CapturedPhoto {
                path,
                file_name,
                byte_len: meta.len(),
            });
        }
        captures.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        Ok(captures)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hot_folder_tether_ignores_existing_and_temp_files_and_deduplicates_new_captures() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("existing.jpg"), b"old-photo").unwrap();

        let mut mgr = CameraSessionManager::new();
        mgr.connect_hot_folder(
            "Canon EOS R5 (Tether)".into(),
            TetherSettings {
                watch_dir: dir.path().to_owned(),
                auto_import: true,
                apply_active_preset: true,
            },
        )
        .unwrap();

        // Pre-existing file is not re-emitted.
        assert!(mgr.poll_new_captures().unwrap().is_empty());

        // Write temp/zero-byte files (ignored) and two valid captures (JPEG + CR3).
        fs::write(dir.path().join("IMG_0001.jpg.part"), b"partial").unwrap();
        fs::write(dir.path().join("empty.jpg"), b"").unwrap();
        fs::write(dir.path().join("IMG_0001.JPG"), b"jpeg-bytes").unwrap();
        fs::write(dir.path().join("IMG_0002.CR3"), b"raw-bytes-123").unwrap();

        let first = mgr.poll_new_captures().unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].file_name, "IMG_0001.JPG");
        assert_eq!(first[1].file_name, "IMG_0002.CR3");

        // Second poll deduplicates already ingested captures.
        assert!(mgr.poll_new_captures().unwrap().is_empty());

        mgr.update_settings(false, false).unwrap();
        mgr.disconnect();
        assert_eq!(mgr.state(), &CameraState::Disconnected);
        assert!(mgr.update_settings(true, true).is_err());
    }
}
