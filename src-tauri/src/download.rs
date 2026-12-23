use super::err;
use pk_photo_core::packs;
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const BASE: &str = "https://pkfoto-assets-staging.clf-api.workers.dev/pkfoto";
use std::sync::OnceLock;
use tauri::Emitter;
pub fn enabled() -> bool {
    cfg!(debug_assertions) || option_env!("PK_ASSET_ORIGIN").is_some()
}
fn origin() -> String {
    #[cfg(test)]
    if let Ok(port) = std::env::var("PK_TEST_LOOPBACK_PORT") {
        return format!("http://127.0.0.1:{}/pkfoto", port.parse::<u16>().unwrap());
    }
    option_env!("PK_ASSET_ORIGIN").unwrap_or(BASE).to_owned()
}
const MODEL_BASE: &str = "https://pkfoto-models-staging.clf-api.workers.dev/pkfoto";
fn model_token() -> Option<String> {
    std::env::var("PK_MODEL_TOKEN")
        .ok()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
pub async fn prepare_models(root: &Path) -> Result<(), String> {
    if model_token().is_none() && manifest().await.models.is_empty() {
        return Ok(());
    }
    let local = std::env::current_exe()
        .map_err(err)?
        .parent()
        .ok_or("Missing install directory")?
        .join("ai");
    portrait_models(root, &local).await?;
    Ok(())
}
fn pins() -> [(&'static str, &'static str, usize); 4] {
    use pk_photo_core::ultra::{FACE_HASH, LANDMARK_HASH, MATTING_HASH, PARSING_HASH};
    [
        ("face", FACE_HASH, 1270727),
        ("landmark", LANDMARK_HASH, 5775014),
        ("matting", MATTING_HASH, 25888640),
        ("parsing", PARSING_HASH, 52588603),
    ]
}
pub fn model_status(root: &Path, local: &Path) -> serde_json::Value {
    let cache = root.join(CACHE);
    let rows = pins().map(|(id, pin, size)| {
        let hash = pin.to_ascii_lowercase();
        let valid = |path: PathBuf| {
            path.metadata().is_ok_and(|f| f.len() == size as u64)
                && fs::read(path).is_ok_and(|data| packs::sha256_hex(&data) == hash)
        };
        let file=cache.join(&hash);
        let partial=cache.join(format!("{hash}.part"));
        let disk_bytes=[&file,&partial].iter().filter(|p|plain(p)).filter_map(|p|p.metadata().ok()).map(|m|m.len()).sum::<u64>();
        let status = if plain(&file) && valid(file.clone()) {
            "cached"
        } else if valid(local.join(format!("{id}.onnx"))) {
            "local"
        } else if plain(&file) {
            "corrupt"
        } else if plain(&partial) {
            "partial"
        } else {
            "missing"
        };
        serde_json::json!({"id":id,"size":size,"status":status,"sha256":hash,"diskBytes":disk_bytes})
    });
    let public_models = parse(include_bytes!("../../worker/manifest.json"))
        .is_some_and(|m| !m.models.is_empty());
    serde_json::json!({"rows":rows,"canDownload":enabled() && (model_token().is_some() || public_models)})
}
const CACHE: &str = "staging-packs";
pub static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
fn report(stage: &str, kind: &str, done: usize, total: usize, speed: f64) {
    if let Some(app) = APP.get() {
        let _ = app.emit(
            "pack-progress",
            serde_json::json!({"stage":stage,"kind":kind,"done":done,"total":total,"speed":speed}),
        );
    }
}
pub fn cache_root(default: PathBuf) -> PathBuf {
    if !cfg!(debug_assertions) {
        return default;
    }
    match std::env::var("PK_QA_RUN")
        .ok()
        .and_then(|s| uuid::Uuid::parse_str(&s).ok())
    {
        Some(id) => std::env::temp_dir().join(format!("pkfoto-qa-{id}")),
        None => default,
    }
}
type Pack = (String, usize);
#[derive(Debug)]
struct Manifest {
    colors: Pack,
    runtime: Pack,
    live: bool,
    models: std::collections::BTreeMap<String, Pack>,
}
fn parse(raw: &[u8]) -> Option<Manifest> {
    let v: serde_json::Value = serde_json::from_slice(raw).ok()?;
    if v["schema"] != 1 || v["target"] != "windows-x86_64" {
        return None;
    }
    let pack = |key: &str, limit: u64| {
        let hash = v[key]["sha256"].as_str()?;
        let bytes = v[key]["bytes"].as_u64()?;
        (packs::valid_sha256_hex(hash) && (1..=limit).contains(&bytes))
            .then(|| (hash.to_owned(), bytes as usize))
    };
    let mut models = std::collections::BTreeMap::new();
    if let Some(entries) = v.get("models") {
        for (id, item) in entries.as_object()? {
            if !matches!(id.as_str(), "face" | "landmark" | "matting" | "parsing") {
                return None;
            }
            let hash = item["sha256"].as_str()?;
            let bytes = item["bytes"].as_u64()?;
            if !packs::valid_sha256_hex(hash) || !(1..=128 * 1024 * 1024).contains(&bytes) {
                return None;
            }
            models.insert(id.clone(), (hash.to_owned(), bytes as usize));
        }
    }
    Some(Manifest {
        models,
        live: false,
        colors: pack("colors", 1048576)?,
        runtime: pack("runtime", 64 * 1024 * 1024)?,
    })
}
async fn remote() -> Option<Manifest> {
    let client = reqwest::Client::builder()
        .https_only(!cfg!(test) || !origin().starts_with("http://127.0.0.1:"))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;
    let mut r = client
        .get(format!("{}/manifest.json", origin()))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mut data = vec![];
    while let Some(b) = r.chunk().await.ok()? {
        if data.len() + b.len() > 16384 {
            return None;
        }
        data.extend_from_slice(&b);
    }
    let mut m = parse(&data)?;
    m.live = true;
    Some(m)
}
async fn manifest() -> &'static Manifest {
    static CURRENT: OnceLock<Manifest> = OnceLock::new();
    if let Some(m) = CURRENT.get() {
        return m;
    }
    report("checking", "json", 0, 0, 0.);
    let m = remote()
        .await
        .unwrap_or_else(|| parse(include_bytes!("../../worker/manifest.json")).unwrap());
    CURRENT.get_or_init(|| m)
}
async fn fetch(root: &Path, pack: &Pack, ext: &str) -> Result<Vec<u8>, String> {
    let (hash, size) = (&pack.0, pack.1);
    let t = std::time::Instant::now();
    if let Some(data) = packs::try_read_cached_pack(root, CACHE, hash, size).map_err(err)? {
        report("cached", ext, size, size, 0.);
        eprintln!("cache {ext} {:?}", t.elapsed());
        return Ok(data);
    }
    for attempt in 1..=3 {
        match download(root, hash, ext, size).await {
            Err(e) if attempt < 3 && e.starts_with("transient:") => {
                report("retrying", ext, 0, size, 0.);
                eprintln!("{e}");
            }
            result => return result,
        }
    }
    unreachable!()
}
fn transient(e: reqwest::Error) -> String {
    format!("transient: {e}")
}
async fn download(root: &Path, hash: &str, ext: &str, size: usize) -> Result<Vec<u8>, String> {
    let partial = root.join(CACHE).join(format!("{hash}.part"));
    let old = match partial.symlink_metadata() {
        Ok(m) if m.is_file() && m.len() < size as u64 => fs::read(&partial).map_err(err)?,
        Ok(m) if !m.is_file() => return Err("Unsafe partial path".into()),
        _ => vec![],
    };
    let mut offset = old.len();
    let client = reqwest::Client::builder()
        .https_only(!cfg!(test) || !origin().starts_with("http://127.0.0.1:"))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(match ext {
            "json" => 6,
            "onnx" => 240,
            _ => 90,
        }))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(err)?;
    let mut request =
        if let Some(token) = model_token().filter(|_| ext == "onnx" && origin() == BASE) {
            client
                .get(format!("{MODEL_BASE}/{hash}.onnx"))
                .bearer_auth(token)
        } else {
            client.get(format!("{}/{hash}.{ext}", origin()))
        }
        .header("Accept-Encoding", "identity");
    if offset > 0 {
        request = request.header("Range", format!("bytes={offset}-"));
    }
    report(
        if offset > 0 { "resuming" } else { "loading" },
        ext,
        offset,
        size,
        0.,
    );
    let start = std::time::Instant::now();
    let mut response = request.send().await.map_err(transient)?;
    match response.status().as_u16() {
        200 => offset = 0,
        206 if offset > 0
            && response
                .headers()
                .get("content-range")
                .and_then(|s| s.to_str().ok())
                == Some(format!("bytes {offset}-{}/{size}", size - 1).as_str()) => {}
        500..=599 => return Err("transient: server".into()),
        _ => return Err(format!("Invalid response {}", response.status())),
    }
    if response
        .content_length()
        .is_some_and(|n| n != (size - offset) as u64)
    {
        return Err("Unexpected length".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(root.join(CACHE)).map_err(err)?;
    tmp.write_all(&old[..offset]).map_err(err)?;
    let mut file = tmp.persist(&partial).map_err(err)?;
    let mut done = offset;
    let mut last = 0;
    while let Some(chunk) = response.chunk().await.map_err(transient)? {
        done += chunk.len();
        if done > size {
            return Err("Oversized pack".into());
        }
        file.write_all(&chunk).map_err(err)?;
        let elapsed = start.elapsed().as_millis();
        if elapsed >= last + 80 || done == size {
            report(
                if offset > 0 { "resuming" } else { "loading" },
                ext,
                done,
                size,
                (done - offset) as f64 / start.elapsed().as_secs_f64().max(0.001),
            );
            last = elapsed;
        }
    }
    drop(file);
    if done != size {
        return Err("transient: incomplete".into());
    }
    let data = fs::read(&partial).map_err(err)?;
    if packs::sha256_hex(&data) != *hash {
        fs::remove_file(&partial).map_err(err)?;
        return Err("transient: checksum mismatch".into());
    }
    fs::rename(&partial, root.join(CACHE).join(hash)).map_err(err)?;
    eprintln!(
        "R2 {ext} offset={offset} bytes={} {:?}",
        size - offset,
        start.elapsed()
    );
    Ok(data)
}
pub async fn colors(root: &Path) -> Result<String, String> {
    let data = fetch(root, &manifest().await.colors, "json").await?;
    String::from_utf8(data).map_err(err)
}
pub async fn runtime(root: &Path) -> Result<PathBuf, String> {
    let m = manifest().await;
    let pack = &m.runtime;
    let data = fetch(root, pack, "zip").await?;
    let root = root.to_owned();
    let hash = pack.0.clone();
    report("installing", "zip", pack.1, pack.1, 0.);
    tauri::async_runtime::spawn_blocking(move || {
        let dir = install(&root, data, hash)?;
        pk_photo_core::ultra::verify_runtime(&dir).map_err(err)?;
        if let Err(e) = prune(&root, m) {
            eprintln!("Deferred cache cleanup: {e}")
        }
        Ok(dir)
    })
    .await
    .map_err(err)?
}
pub fn finished(ok: bool) {
    report(if ok { "ready" } else { "fallback" }, "zip", 0, 0, 0.)
}
fn install(root: &Path, data: Vec<u8>, hash: String) -> Result<PathBuf, String> {
    let dir = root.join(format!("runtime-{hash}"));
    fs::create_dir_all(&dir).map_err(err)?;
    pk_photo_core::real_dir(&dir)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(err)?;
    for name in RUNTIME_FILES {
        let mut entry = archive.by_name(name).map_err(err)?;
        if entry.size() > 24 * 1024 * 1024 {
            return Err("Oversized runtime entry".into());
        }
        let path = dir.join(name);
        let mut bytes = Vec::new();
        std::io::copy(&mut entry, &mut bytes).map_err(err)?;
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
            && fs::read(&path).is_ok_and(|v| v == bytes)
        {
            continue;
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
        tmp.write_all(&bytes).map_err(err)?;
        tmp.persist(path).map_err(err)?;
    }
    Ok(dir)
}
const RUNTIME_FILES: [&str; 8] = [
    "DirectML.dll",
    "onnxruntime.dll",
    "onnxruntime_providers_shared.dll",
    "LICENSE.txt",
    "LICENSE-CODE.txt",
    "ThirdPartyNotices.txt",
    "ORT-LICENSE.txt",
    "ORT-Notices.txt",
];
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_bad_manifest() {
        let src = include_str!("../../worker/manifest.json");
        assert!(parse(src.as_bytes()).is_some());
        for bad in [
            src.replace("windows-x86_64", "darwin"),
            src.replace("11007", "0"),
            src.replace("16308420", "999999999"),
            src.replace("ccb659", "../bad"),
        ] {
            assert!(parse(bad.as_bytes()).is_none());
        }
    }
    #[test]
    #[ignore = "requires staging network and local AI models"]
    fn staging_r2() {
        tauri::async_runtime::block_on(async {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            super::super::license::require().unwrap();
            let data = colors(root).await.unwrap();
            assert_eq!(data, include_str!("../../cdn/dev.json"));
            let live = remote().await.expect("live manifest");
            let hash = &live.runtime.0;
            let url = format!("{BASE}/{hash}.zip");
            let bad = reqwest::Client::new()
                .get(&url)
                .header("Range", format!("bytes={}-", live.runtime.1))
                .send()
                .await
                .unwrap();
            assert_eq!(bad.status(), 416);
            let mut stream = reqwest::get(url).await.unwrap();
            let mut prefix = Vec::new();
            while prefix.len() < 4 * 1024 * 1024 {
                prefix.extend_from_slice(&stream.chunk().await.unwrap().unwrap());
            }
            drop(stream);
            let part = root.join(CACHE).join(format!("{hash}.part"));
            fs::write(&part, &prefix).unwrap();
            let dir = runtime(root).await.unwrap();
            assert!(!part.exists());
            assert_eq!(colors(root).await.unwrap(), data);
            assert_eq!(runtime(root).await.unwrap(), dir);
            fs::write(root.join(CACHE).join(&manifest().await.colors.0), b"broken").unwrap();
            assert_eq!(colors(root).await.unwrap(), data);
            pk_photo_core::ultra::RUNTIME_DIR.set(dir).unwrap();
            let models = Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join("artifacts/ai");
            let mut d = pk_photo_core::ultra::Detector::new(&models, true, false).unwrap();
            d.warm().unwrap();
            let client = reqwest::Client::new();
            assert_eq!(
                client
                    .get(format!("{BASE}/unknown"))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                404
            );
            assert_eq!(
                client
                    .post(format!("{BASE}/{}.json", live.colors.0))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                405
            );
        });
    }
}

fn prune(root: &Path, m: &Manifest) -> Result<(), String> {
    if !m.live {
        return Ok(());
    }
    pk_photo_core::real_dir(root)?;
    for (hash, size) in [&m.colors, &m.runtime] {
        if packs::try_read_cached_pack(root, CACHE, hash, *size)
            .map_err(err)?
            .is_none()
        {
            return Ok(());
        }
    }
    let current = root.join(format!("runtime-{}", m.runtime.0));
    pk_photo_core::real_dir(&current)?;
    if !RUNTIME_FILES
        .iter()
        .all(|name| current.join(name).is_file())
    {
        return Ok(());
    }
    let cache = root.join(CACHE);
    pk_photo_core::real_dir(&cache)?;
    let mut active = vec![&m.colors.0, &m.runtime.0];
    active.extend(m.models.values().map(|p| &p.0));
    for item in fs::read_dir(&cache).map_err(err)? {
        let item = item.map_err(err)?;
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        let hash = name.strip_suffix(".part").unwrap_or(name);
        if packs::valid_sha256_hex(hash)
            && !pins()
                .iter()
                .any(|(_, pin, _)| pin.eq_ignore_ascii_case(hash))
            && !active.iter().any(|x| x.as_str() == hash)
            && plain(&item.path())
        {
            fs::remove_file(item.path()).map_err(err)?;
        }
    }
    for item in fs::read_dir(root).map_err(err)? {
        let dir = item.map_err(err)?.path();
        if dir == current
            || !dir
                .file_name()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("runtime-"))
                .is_some_and(packs::valid_sha256_hex)
            || pk_photo_core::real_dir(&dir).is_err()
        {
            continue;
        }
        for name in RUNTIME_FILES {
            let path = dir.join(name);
            if plain(&path) {
                fs::remove_file(path).map_err(err)?;
            }
        }
        if fs::read_dir(&dir).map_err(err)?.next().is_none() {
            fs::remove_dir(dir).map_err(err)?;
        }
    }
    Ok(())
}
fn plain(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0)
}

static MODEL_LOCK: tauri::async_runtime::Mutex<()> = tauri::async_runtime::Mutex::const_new(());

pub async fn clear_model(root: &Path, id: &str) -> Result<(), String> {
    let _guard = MODEL_LOCK.lock().await;
    let (_, pin, _) = pins()
        .into_iter()
        .find(|p| p.0 == id)
        .ok_or("Unknown portrait model")?;
    let cache = root.join(CACHE);
    pk_photo_core::real_dir(root)?;
    pk_photo_core::real_dir(&cache)?;
    let key = pin.to_ascii_lowercase();
    for path in [cache.join(format!("{key}.part")), cache.join(key)] {
        if plain(&path) {
            fs::remove_file(path).map_err(err)?;
        }
    }
    Ok(())
}

#[test]
fn scoped_model_cleanup() {
    tauri::async_runtime::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let cache = root.join(CACHE);
        fs::create_dir(&cache).unwrap();
        let key = pins()[0].1.to_ascii_lowercase();
        for name in [
            key.clone(),
            format!("{key}.part"),
            pins()[1].1.to_ascii_lowercase(),
            "photo.jpg".to_owned(),
        ] {
            fs::write(cache.join(name), b"bad").unwrap();
        }
        let status = model_status(root, root);
        assert_eq!(status["rows"][0]["status"], "corrupt");
        assert_eq!(status["rows"][0]["diskBytes"], 6);
        assert!(clear_model(root, "../photo.jpg").await.is_err());
        clear_model(root, "face").await.unwrap();
        assert!(cache.join("photo.jpg").is_file());
        assert!(cache.join(pins()[1].1.to_ascii_lowercase()).is_file());
        assert_eq!(model_status(root, root)["rows"][0]["diskBytes"], 0);
    });
}

pub async fn portrait_models(root: &Path, local: &Path) -> Result<bool, String> {
    ensure_models(root, local, &["face", "landmark", "matting", "parsing"]).await
}

pub async fn ensure_models(root: &Path, local: &Path, ids: &[&str]) -> Result<bool, String> {
    use pk_photo_core::ultra::MODEL_CACHE;
    let _guard = MODEL_LOCK.lock().await;
    let initialized = MODEL_CACHE.get().is_some();
    let m = manifest().await;
    use futures_util::{StreamExt, TryStreamExt, stream};
    let mut jobs = Vec::new();
    for (id, pin, size) in pins() {
        if !ids.contains(&id) {
            continue;
        }
        let pinned = (pin.to_ascii_lowercase(), size);
        let cached = root.join(CACHE).join(&pinned.0);
        let pack = if cached.is_file() || (model_token().is_some() && origin() == BASE) {
            &pinned
        } else if let Some(pack) = m.models.get(id) {
            pack
        } else {
            continue;
        };
        if initialized
            && cached.is_file()
            && fs::read(&cached).is_ok_and(|b| packs::sha256_hex(&b) == pinned.0)
        {
            continue;
        }
        if !pack.0.eq_ignore_ascii_case(pin) {
            return Err(format!("Unsupported model {id}"));
        }
        let file = local.join(format!("{id}.onnx"));
        if file.metadata().is_ok_and(|f| f.len() == pack.1 as u64)
            && fs::read(file).is_ok_and(|b| packs::sha256_hex(&b) == pack.0)
        {
            continue;
        }
        jobs.push(pack.clone());
    }
    let updated = !jobs.is_empty();
    stream::iter(jobs)
        .map(|pack| async move { fetch(root, &pack, "onnx").await.map(|_| ()) })
        .buffer_unordered(2)
        .try_collect::<Vec<_>>()
        .await?;
    if updated {
        let _ = MODEL_CACHE.set(root.join(CACHE));
        report("modelsReady", "onnx", 0, 0, 0.);
    }
    Ok(updated)
}

#[test]
#[ignore = "run via node tests/model-stream.mjs with local models"]
fn local_model_stream() {
    use pk_photo_core::ultra::{Detector, RUNTIME_DIR};
    assert!(origin() != BASE || model_token().is_some());
    tauri::async_runtime::block_on(async {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let local = root.join("empty");
        if origin() != BASE {
            assert_eq!(manifest().await.models.len(), 4);
        }
        assert!(!root.join(CACHE).exists());
        if origin() == BASE {
            let hash = pins()[0].1.to_ascii_lowercase();
            let url = format!("{MODEL_BASE}/{hash}.onnx");
            assert_eq!(reqwest::get(&url).await.unwrap().status(), 403);
            let response = reqwest::Client::new()
                .get(url)
                .bearer_auth(model_token().unwrap())
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
            let prefix = response.bytes().await.unwrap();
            fs::create_dir_all(root.join(CACHE)).unwrap();
            fs::write(
                root.join(CACHE).join(format!("{hash}.part")),
                &prefix[..65536],
            )
            .unwrap();
        }
        let before = model_status(root, &local);
        assert_eq!(before["rows"][1]["status"], "missing");
        if origin() == BASE {
            assert_eq!(before["rows"][0]["status"], "partial");
        }
        let a = portrait_models(root, &local).await;
        let b = portrait_models(root, &local).await;
        assert!(a.unwrap());
        for row in model_status(root, &local)["rows"].as_array().unwrap() {
            assert_eq!(row["status"], "cached");
        }
        assert!(!b.unwrap());
        assert_eq!(fs::read_dir(root.join(CACHE)).unwrap().count(), 4);
        RUNTIME_DIR
            .set(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .unwrap()
                    .join("artifacts/ai"),
            )
            .unwrap();
        let mut detector = Detector::new(&local, true, false).unwrap();
        detector.warm().unwrap();
        let image = vec![128; 112 * 112 * 4];
        let face = pk_photo_core::portrait::FaceRegion {
            x: 0.,
            y: 0.,
            w: 1.,
            h: 1.,
            confidence: 1.,
        };
        assert_eq!(detector.points(&image, 112, 112, &face).unwrap().len(), 106);
        let matte = detector.matte(&image, 112, 112).unwrap();
        assert_eq!(matte.alpha.len(), (matte.width * matte.height) as usize);
        let parsed = detector.parse_face(&image, 112, 112, Some(&face)).unwrap();
        assert_eq!(parsed.classes.len(), (parsed.width * parsed.height) as usize);
    });
}

#[test]
#[ignore = "requires live R2 staging network"]
fn live_r2_four_models() {
    tauri::async_runtime::block_on(async {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let local = root.join("empty");
        let live = remote().await.expect("live R2 manifest");
        assert_eq!(live.models.len(), 4);
        assert!(portrait_models(root, &local).await.unwrap());
        let st = model_status(root, &local);
        let rows = st["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        for row in rows {
            assert_eq!(row["status"], "cached", "model {row:?} not cached");
        }
        // Second call must be a cache hit without re-downloading.
        assert!(!portrait_models(root, &local).await.unwrap());
    });
}

#[test]
fn cleanup_requires_verified_targets_and_preserves_unmanaged_data() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut m = parse(include_bytes!("../../worker/manifest.json")).unwrap();
    m.colors = (packs::sha256_hex(b"color"), 5);
    m.runtime = (packs::sha256_hex(b"runtime"), 7);
    let cache = root.join(CACHE);
    fs::create_dir(&cache).unwrap();
    let old = "a".repeat(64);
    let old_dir = root.join(format!("runtime-{old}"));
    let current = root.join(format!("runtime-{}", m.runtime.0));
    for path in [&old_dir, &current] {
        fs::create_dir(path).unwrap();
        for name in RUNTIME_FILES {
            fs::write(path.join(name), b"fixture").unwrap();
        }
    }
    let unknown = old_dir.join("user.jpg");
    fs::write(&unknown, b"keep").unwrap();
    let retired = cache.join(&old);
    fs::write(&retired, b"old").unwrap();
    fs::write(cache.join(&m.colors.0), b"color").unwrap();
    let runtime = cache.join(&m.runtime.0);
    fs::write(&runtime, b"runtime").unwrap();
    prune(root, &m).unwrap();
    assert!(retired.exists());
    m.live = true;
    fs::write(&runtime, b"corrupt").unwrap();
    prune(root, &m).unwrap();
    assert!(retired.exists());
    fs::write(&runtime, b"runtime").unwrap();
    let model = "b".repeat(64);
    m.models.insert("face".into(), (model.clone(), 123));
    let partial = cache.join(format!("{model}.part"));
    fs::write(&partial, b"part").unwrap();
    prune(root, &m).unwrap();
    prune(root, &m).unwrap();
    assert!(partial.exists() && unknown.exists() && current.join("DirectML.dll").exists());
    assert!(!retired.exists() && !old_dir.join("DirectML.dll").exists());
}
