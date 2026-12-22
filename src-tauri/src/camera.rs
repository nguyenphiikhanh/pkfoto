// Tauri IPC commands for hot-folder tethered shooting (Windows and macOS).
use crate::{Shared, err, license, media};
use pk_photo_core::camera::{CameraSessionManager, CameraState as CoreCameraState, TetherSettings};
use serde_json::{Value, json};
use std::sync::Mutex;
use tauri::State;

#[derive(Default)]
pub struct CameraState(Mutex<CameraSessionManager>);

fn check(state: &Shared<'_>) -> Result<(), String> {
    license::require()?;
    if !state.lock().map_err(err)?.ready {
        return Err("Unavailable".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn camera_connect_folder(
    state: Shared<'_>,
    camera: State<'_, CameraState>,
    device_name: Option<String>,
    auto_import: Option<bool>,
    apply_active_preset: Option<bool>,
) -> Result<bool, String> {
    check(&state)?;
    let Some(dir) = rfd::AsyncFileDialog::new().pick_folder().await else {
        return Ok(false);
    };
    check(&state)?;
    let mut mgr = camera.0.lock().map_err(err)?;
    mgr.connect_hot_folder(
        device_name.unwrap_or_else(|| "Hot-folder tether".into()),
        TetherSettings {
            watch_dir: dir.path().to_owned(),
            auto_import: auto_import.unwrap_or(true),
            apply_active_preset: apply_active_preset.unwrap_or(false),
        },
    )?;
    Ok(true)
}

#[tauri::command]
pub fn camera_disconnect(state: Shared<'_>, camera: State<'_, CameraState>) -> Result<(), String> {
    check(&state)?;
    camera.0.lock().map_err(err)?.disconnect();
    Ok(())
}

#[tauri::command]
pub fn camera_status(state: Shared<'_>, camera: State<'_, CameraState>) -> Result<Value, String> {
    check(&state)?;
    let mgr = camera.0.lock().map_err(err)?;
    Ok(match mgr.state() {
        CoreCameraState::Disconnected => json!({ "connected": false }),
        CoreCameraState::Connected {
            device_name,
            backend,
            settings,
        } => json!({
            "connected": true,
            "device_name": device_name,
            "backend": backend.as_str(),
            "auto_import": settings.auto_import,
            "apply_active_preset": settings.apply_active_preset,
        }),
    })
}

#[tauri::command]
pub fn camera_poll(
    app: tauri::AppHandle,
    state: Shared<'_>,
    camera: State<'_, CameraState>,
) -> Result<Vec<Value>, String> {
    check(&state)?;
    let captures = camera.0.lock().map_err(err)?.poll_new_captures()?;
    if captures.is_empty() {
        return Ok(Vec::new());
    }
    let paths: Vec<_> = captures.into_iter().map(|c| c.path).collect();
    media::register_paths(&app, &state, &paths)
}
