// Tauri IPC surface for AI runtime telemetry, cancellation, adapter invalidation and face detection.
use crate::{Shared, err, license};
use pk_photo_core::{ai_pipeline::AiCoordinator, portrait::detect_portrait_regions};
use serde_json::{Value, json};
use tauri::State;

pub struct AiState {
    coordinator: AiCoordinator<()>,
}

impl Default for AiState {
    fn default() -> Self {
        // Default 512 MiB budget until refreshed from hardware_snapshot workload planning.
        Self {
            coordinator: AiCoordinator::new(512 * 1024 * 1024),
        }
    }
}

fn check(state: &Shared<'_>) -> Result<(), String> {
    license::require()?;
    if !state.lock().map_err(err)?.ready {
        return Err("Unavailable".into());
    }
    Ok(())
}

#[tauri::command]
pub fn ai_runtime_status(state: Shared<'_>, ai: State<'_, AiState>) -> Result<Value, String> {
    check(&state)?;
    let s = ai.coordinator.stats();
    Ok(json!({
        "physical_loads": s.physical_loads,
        "coalesced_loads": s.coalesced_loads,
        "cache_hits": s.cache_hits,
        "weight_uploads": s.weight_uploads,
        "total_transfer_bytes": s.total_transfer_bytes,
        "evictions": s.evictions,
        "reloads": s.reloads,
        "peak_resident_bytes": s.peak_resident_bytes,
        "current_resident_bytes": s.current_resident_bytes,
        "active_leases": s.active_leases,
        "buffer_pool_hits": s.buffer_pool_hits,
        "buffer_pool_misses": s.buffer_pool_misses,
    }))
}

#[tauri::command]
pub fn ai_cancel_load(
    state: Shared<'_>,
    ai: State<'_, AiState>,
    request_id: String,
) -> Result<bool, String> {
    check(&state)?;
    Ok(ai.coordinator.cancel_request(&request_id))
}

#[tauri::command]
pub fn ai_invalidate_gpu(
    state: Shared<'_>,
    ai: State<'_, AiState>,
    adapter_luid: Option<String>,
) -> Result<(), String> {
    check(&state)?;
    ai.coordinator.invalidate_adapter(adapter_luid.as_deref());
    Ok(())
}

#[tauri::command(async)]
pub fn ai_detect_faces(
    state: Shared<'_>,
    request: tauri::ipc::Request<'_>,
) -> Result<Vec<Value>, String> {
    check(&state)?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Invalid body".into());
    };
    let header = |key: &str| request.headers().get(key).and_then(|s| s.to_str().ok());
    let width: u32 = header("x-width")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing width")?;
    let height: u32 = header("x-height")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing height")?;
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err("Invalid detection dimensions".into());
    }
    let faces = detect_portrait_regions(data, width, height)?;
    Ok(faces
        .into_iter()
        .map(|f| {
            json!({
                "x": f.x,
                "y": f.y,
                "w": f.w,
                "h": f.h,
                "confidence": f.confidence,
            })
        })
        .collect())
}
