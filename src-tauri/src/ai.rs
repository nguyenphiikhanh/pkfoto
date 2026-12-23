use crate::{Shared, err, license};
use pk_photo_core::{
    ai_pipeline::AiCoordinator,
    portrait::{FaceRegion, detect_portrait_regions},
    retouch::{LiquifyStroke, PortraitAnalysis, RetouchParams, apply_portrait_retouch},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};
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

#[derive(Default)]
struct AnalysisCache {
    order: VecDeque<String>,
    entries: HashMap<String, PortraitAnalysis>,
}

impl AnalysisCache {
    fn get(&self, key: &str) -> Option<PortraitAnalysis> {
        self.entries.get(key).cloned()
    }
    fn insert(&mut self, key: String, value: PortraitAnalysis) {
        if !self.entries.contains_key(&key) {
            if self.order.len() >= 8 {
                if let Some(old) = self.order.pop_front() {
                    self.entries.remove(&old);
                }
            }
            self.order.push_back(key.clone());
        }
        self.entries.insert(key, value);
    }
    fn clear(&mut self) {
        self.order.clear();
        self.entries.clear();
    }
}

static ANALYSIS_CACHE: std::sync::LazyLock<Mutex<AnalysisCache>> =
    std::sync::LazyLock::new(|| Mutex::new(AnalysisCache::default()));

static CUSTOM_BG: std::sync::LazyLock<Mutex<Option<(Vec<u8>, u32, u32)>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));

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
pub fn ai_clear_analysis(state: Shared<'_>) -> Result<(), String> {
    check(&state)?;
    ANALYSIS_CACHE.lock().map_err(err)?.clear();
    *CUSTOM_BG.lock().map_err(err)? = None;
    Ok(())
}

#[tauri::command]
pub fn ai_set_custom_bg(
    state: Shared<'_>,
    request: tauri::ipc::Request<'_>,
) -> Result<bool, String> {
    check(&state)?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Invalid body".into());
    };
    if data.is_empty() {
        *CUSTOM_BG.lock().map_err(err)? = None;
        return Ok(false);
    }
    let header = |key: &str| request.headers().get(key).and_then(|s| s.to_str().ok());
    let width: u32 = header("x-width")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing width")?;
    let height: u32 = header("x-height")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing height")?;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err("Invalid custom background dimensions".into());
    }
    if data.len() != width as usize * height as usize * 4 {
        return Err("Invalid custom background RGBA".into());
    }
    *CUSTOM_BG.lock().map_err(err)? = Some((data.to_vec(), width, height));
    Ok(true)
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
        match crate::download::ensure_models(&root, &local, &["face", "landmark"]).await {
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

/// Analyze a portrait once (Face + 106 landmarks + MODNet hair-strand matting + BiSeNet 19-class
/// face parsing), downloading any missing ONNX models on demand from Cloudflare R2, and cache
/// the result in Rust for fast interactive retouch and full-resolution export.
#[tauri::command]
pub async fn ai_analyze_portrait(
    _app: tauri::AppHandle,
    state: Shared<'_>,
    request: tauri::ipc::Request<'_>,
) -> Result<Value, String> {
    check(&state)?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Invalid body".into());
    };
    let header = |key: &str| request.headers().get(key).and_then(|s| s.to_str().ok());
    let photo_id = header("x-photo-id").unwrap_or("default").to_owned();
    let width: u32 = header("x-width")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing width")?;
    let height: u32 = header("x-height")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing height")?;
    let need_matte = header("x-need-matte").unwrap_or("1") != "0";
    let need_parse = header("x-need-parse").unwrap_or("1") != "0";
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err("Invalid analysis dimensions".into());
    }
    if data.len() != width as usize * height as usize * 4 {
        return Err("Invalid RGBA frame".into());
    }

    if let Some(cached) = ANALYSIS_CACHE.lock().map_err(err)?.get(&photo_id) {
        if (!need_matte || cached.has_matte()) && (!need_parse || cached.has_parsing()) {
            return Ok(analysis_summary(&cached));
        }
    }

    #[cfg(windows)]
    {
        if let Some(local) = model_dir().filter(|_| crate::download::enabled()) {
            use tauri::Manager;
            let root =
                crate::download::cache_root(_app.path().app_local_data_dir().map_err(err)?);
            let mut wanted = vec!["face", "landmark"];
            if need_matte {
                wanted.push("matting");
            }
            if need_parse {
                wanted.push("parsing");
            }
            match crate::download::ensure_models(&root, &local, &wanted).await {
                Ok(true) => *DETECTOR.lock().map_err(err)? = None,
                Ok(false) => {}
                Err(e) => eprintln!("R2 model download fallback: {e}"),
            }
        }
    }

    let bytes = data.to_vec();
    let existing = ANALYSIS_CACHE.lock().map_err(err)?.get(&photo_id);
    let analysis = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        {
            native_analyze(&bytes, width, height, need_matte, need_parse, existing)
        }
        #[cfg(not(windows))]
        {
            let _ = (need_matte, need_parse);
            let mut a = existing.unwrap_or_default();
            if a.face.is_none() {
                a.face = detect_portrait_regions(&bytes, width, height)
                    .ok()
                    .and_then(|v| v.into_iter().next());
            }
            a
        }
    })
    .await
    .map_err(err)?;

    check(&state)?;
    let summary = analysis_summary(&analysis);
    ANALYSIS_CACHE
        .lock()
        .map_err(err)?
        .insert(photo_id, analysis);
    Ok(summary)
}

fn analysis_summary(a: &PortraitAnalysis) -> Value {
    json!({
        "face": a.face.as_ref().map(|f| json!({
            "x": f.x, "y": f.y, "w": f.w, "h": f.h, "confidence": f.confidence
        })),
        "landmarks": a.landmarks,
        "hasMatte": a.has_matte(),
        "hasParsing": a.has_parsing(),
    })
}

fn parse_retouch_params(raw_json: &str) -> Result<RetouchParams, String> {
    let v: Value = serde_json::from_str(raw_json).map_err(err)?;
    let num = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    let str_or = |k: &str, d: &str| {
        v.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or(d)
            .to_owned()
    };
    let mask = v.get("mask").and_then(|m| {
        Some([
            m.get("x")?.as_f64()? as f32,
            m.get("y")?.as_f64()? as f32,
            m.get("w")?.as_f64()? as f32,
            m.get("h")?.as_f64()? as f32,
        ])
    });
    let liquify = v
        .get("liquify")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    Some(LiquifyStroke {
                        from_x: s.get("fromX")?.as_f64()? as f32,
                        from_y: s.get("fromY")?.as_f64()? as f32,
                        to_x: s.get("toX")?.as_f64()? as f32,
                        to_y: s.get("toY")?.as_f64()? as f32,
                        radius: s.get("radius").and_then(|r| r.as_f64()).unwrap_or(0.08) as f32,
                        strength: s.get("strength").and_then(|r| r.as_f64()).unwrap_or(0.55) as f32,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(RetouchParams {
        blemish: num("blemish"),
        skin_smooth: num("skinSmooth"),
        skin_whiten: num("skinWhiten"),
        dark_circles: num("darkCircles"),
        contour_3d: num("contour3d"),
        sharpen: num("sharpen"),
        face_slim: num("faceSlim"),
        chin_length: num("chinLength"),
        eye_enlarge: num("eyeEnlarge"),
        nose_slim: num("noseSlim"),
        mouth_smile: num("mouthSmile"),
        forehead: num("forehead"),
        teeth_whiten: num("teethWhiten"),
        eye_brighten: num("eyeBrighten"),
        lip_intensity: num("lipIntensity"),
        lip_color: str_or("lipColor", "rose"),
        blush: num("blush"),
        brow_enhance: num("browEnhance"),
        hair_polish: num("hairPolish"),
        bg_blur: num("bgBlur"),
        bg_clean: num("bgClean"),
        bg_mode: str_or("bgMode", "original"),
        cloth_smooth: num("clothSmooth"),
        liquify,
        vignette: num("vignette"),
        mask,
        split_x: num("splitX"),
    })
}

/// Apply the full Rust portrait retouching pipeline on an RGBA frame using the cached AI analysis.
/// Returns raw RGBA bytes via Tauri binary IPC (`Response`) with zero base64/JSON encoding overhead.
#[tauri::command]
pub async fn ai_retouch_frame(
    state: Shared<'_>,
    request: tauri::ipc::Request<'_>,
) -> Result<tauri::ipc::Response, String> {
    check(&state)?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Invalid body".into());
    };
    let header = |key: &str| request.headers().get(key).and_then(|s| s.to_str().ok());
    let photo_id = header("x-photo-id").unwrap_or("default").to_owned();
    let width: u32 = header("x-width")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing width")?;
    let height: u32 = header("x-height")
        .and_then(|v| v.parse().ok())
        .ok_or("Missing height")?;
    if width == 0 || height == 0 || width > 12000 || height > 12000 {
        return Err("Invalid frame dimensions".into());
    }
    if data.len() != width as usize * height as usize * 4 {
        return Err("Invalid RGBA frame length".into());
    }
    let params_b64 = header("x-params").ok_or("Missing retouch params")?;
    use base64::Engine;
    let params_bytes = base64::engine::general_purpose::STANDARD
        .decode(params_b64)
        .map_err(err)?;
    let params_str = String::from_utf8(params_bytes).map_err(err)?;
    let params = parse_retouch_params(&params_str)?;

    let analysis = ANALYSIS_CACHE
        .lock()
        .map_err(err)?
        .get(&photo_id)
        .unwrap_or_default();
    let custom_bg = if params.bg_mode == "custom" {
        CUSTOM_BG.lock().map_err(err)?.clone()
    } else {
        None
    };

    let mut rgba = data.to_vec();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let bg_ref = custom_bg
            .as_ref()
            .map(|(b, bw, bh)| (b.as_slice(), *bw, *bh));
        apply_portrait_retouch(&mut rgba, width, height, &params, &analysis, bg_ref)?;
        Ok::<Vec<u8>, String>(rgba)
    })
    .await
    .map_err(err)??;

    Ok(tauri::ipc::Response::new(result))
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
    Option<Vec<FaceRegion>>,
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

#[cfg(windows)]
fn native_analyze(
    data: &[u8],
    w: u32,
    h: u32,
    need_matte: bool,
    need_parse: bool,
    existing: Option<PortraitAnalysis>,
) -> PortraitAnalysis {
    use std::time::Instant;
    let mut analysis = existing.unwrap_or_default();
    let Ok(mut slot) = DETECTOR.lock() else {
        return analysis;
    };
    let Some(dir) = model_dir() else {
        return analysis;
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
        let mut ok = true;
        if analysis.face.is_none() {
            match d.detect(data, w, h) {
                Ok(faces) => {
                    if let Some(f) = faces.into_iter().next() {
                        if let Ok(pts) = d.points(data, w, h, &f) {
                            analysis.landmarks = pts;
                        }
                        analysis.face = Some(f);
                    }
                }
                Err(_) => ok = false,
            }
        }
        if ok && need_matte && !analysis.has_matte() {
            match d.matte(data, w, h) {
                Ok(m) => {
                    analysis.matte_w = m.width;
                    analysis.matte_h = m.height;
                    analysis.matte = m.alpha;
                }
                Err(e) => {
                    eprintln!("Matting failed (gpu={}): {e}", d.gpu);
                    if d.gpu {
                        ok = false;
                    }
                }
            }
        }
        if ok && need_parse && !analysis.has_parsing() {
            match d.parse_face(data, w, h, analysis.face.as_ref()) {
                Ok(p) => {
                    analysis.parse_w = p.width;
                    analysis.parse_h = p.height;
                    analysis.parse_classes = p.classes;
                    analysis.parse_crop = p.crop;
                }
                Err(e) => {
                    eprintln!("Face parsing failed (gpu={}): {e}", d.gpu);
                    if d.gpu {
                        ok = false;
                    }
                }
            }
        }
        *last = Instant::now();
        if ok {
            break;
        }
        let retry = d.gpu;
        *slot = None;
        if !retry {
            break;
        }
    }
    if analysis.face.is_none() {
        analysis.face = detect_portrait_regions(data, w, h)
            .ok()
            .and_then(|v| v.into_iter().next());
    }
    analysis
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
