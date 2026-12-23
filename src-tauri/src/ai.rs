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
    #[cfg(windows)]
    {
        *DETECTOR.lock().map_err(err)? = None;
    }
    ai.coordinator.invalidate_adapter(adapter_luid.as_deref());
    Ok(())
}

#[tauri::command]
pub async fn ai_detect_faces(
    _app: tauri::AppHandle,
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
    if data.len() != width as usize * height as usize * 4 {
        return Err("Invalid RGBA frame".into());
    }
    #[cfg(windows)]
    if let Some(local) = model_dir().filter(|_| {
        crate::download::enabled()
            && (pk_photo_core::ultra::MODEL_CACHE.get().is_none()
                || DETECTOR.lock().is_ok_and(|slot| slot.is_none()))
    }) {
        use tauri::Manager;
        let root = crate::download::cache_root(_app.path().app_local_data_dir().map_err(err)?);
        match crate::download::portrait_models(&root, &local).await {
            Ok(true) => *DETECTOR.lock().map_err(err)? = None,
            Ok(false) => {}
            Err(e) => {
                crate::download::finished(false);
                eprintln!("Model fallback: {e}");
            }
        }
    }
    #[cfg(windows)]
    let (regions, points) = native_detect(data, width, height);
    #[cfg(not(windows))]
    let (regions, points) = (None, Vec::<[f32; 2]>::new());
    let faces = match regions {
        Some(faces) => faces,
        None => detect_portrait_regions(data, width, height)?,
    };
    check(&state)?;
    Ok(faces
        .into_iter()
        .enumerate()
        .map(|(i, f)| {
            json!({
                "landmarks": if i==0 {points.as_slice()} else {&[]},
                "x": f.x,
                "y": f.y,
                "w": f.w,
                "h": f.h,
                "confidence": f.confidence,
            })
        })
        .collect())
}

#[cfg(windows)]
use pk_photo_core::ultra::Detector;
#[cfg(windows)]

static DETECTOR: std::sync::Mutex<Option<(Detector, std::time::Instant)>> =
    std::sync::Mutex::new(None);

#[cfg(windows)]
use pk_photo_core::ultra::{can_preload, local_memory, should_release};

#[cfg(windows)]
fn model_dir() -> Option<std::path::PathBuf> {
    if cfg!(debug_assertions) {
        let qa = crate::download::cache_root(std::path::PathBuf::new());
        if !qa.as_os_str().is_empty()
            && std::env::var_os("PK_MODEL_UI_TEST").is_some()
            && std::env::var_os("PK_RETOUCH_BENCH").is_none()
        {
            return Some(qa.join("empty-ai"));
        }
        Some(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()?
                .join("artifacts/ai"),
        )
    } else {
        Some(std::env::current_exe().ok()?.parent()?.join("ai"))
    }
}

#[cfg(windows)]
pub fn preload() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        thread::spawn(|| {
            if let Some(dir) = model_dir().filter(|p| p.join("face.onnx").is_file()) {
                if let Ok(mut slot) = DETECTOR.lock() {
                    if slot.is_none() && can_preload(local_memory()) {
                        if let Ok(mut d) = Detector::new(&dir, true, false) {
                            if d.warm().is_ok() && !should_release(true, 0, local_memory()) {
                                *slot = Some((d, Instant::now()));
                            }
                        }
                    }
                }
            }
            loop {
                thread::sleep(Duration::from_secs(10));
                if let Ok(mut slot) = DETECTOR.try_lock() {
                    if slot.as_ref().is_some_and(|(d, last)| {
                        should_release(d.gpu, last.elapsed().as_secs(), local_memory())
                    }) {
                        *slot = None;
                    }
                }
            }
        });
    });
}

#[cfg(windows)]
fn native_detect(
    data: &[u8],
    w: u32,
    h: u32,
) -> (
    Option<Vec<pk_photo_core::portrait::FaceRegion>>,
    Vec<[f32; 2]>,
) {
    use std::time::Instant;
    let Ok(mut slot) = DETECTOR.lock() else {
        return (None, vec![]);
    };
    let Some(dir) = model_dir() else {
        return (None, vec![]);
    };
    if slot
        .as_ref()
        .is_some_and(|(d, _)| d.gpu && should_release(true, 0, local_memory()))
    {
        *slot = None;
    }
    for gpu in [true, false] {
        if slot.is_none() {
            if gpu && !can_preload(local_memory()) {
                continue;
            }
            let Ok(d) = Detector::new(&dir, gpu, false) else {
                continue;
            };
            *slot = Some((d, Instant::now()));
        }
        let (d, last) = slot.as_mut().unwrap();
        let result = d.detect(data, w, h).and_then(|faces| {
            let pts = match faces.first() {
                Some(f) => d.points(data, w, h, f)?,
                None => vec![],
            };
            Ok((faces, pts))
        });
        *last = Instant::now();
        if let Ok((faces, pts)) = result {
            return (Some(faces), pts);
        }
        let retry = d.gpu;
        *slot = None;
        if !retry {
            break;
        }
    }
    (None, vec![])
}

#[tauri::command]
pub async fn portrait_assets(
    app: tauri::AppHandle,
    state: Shared<'_>,
    install: bool,
    remove: Option<String>,
) -> Result<Value, String> {
    check(&state)?;
    #[cfg(windows)]
    {
        use crate::download;
        use tauri::Manager;
        let root = download::cache_root(app.path().app_local_data_dir().map_err(err)?);
        let local = model_dir().ok_or("Missing model directory")?;
        if let Some(id) = remove {
            download::clear_model(&root, &id).await?;
            *DETECTOR.lock().map_err(err)? = None;
        } else if install && download::enabled() {
            match download::portrait_models(&root, &local).await {
                Ok(true) => *DETECTOR.lock().map_err(err)? = None,
                Ok(false) => {}
                Err(e) => {
                    download::finished(false);
                    return Err(e);
                }
            }
        }
        Ok(download::model_status(&root, &local))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, install, remove);
        Ok(Value::Null)
    }
}
