// Store only paths selected through the native file picker. The WebView receives opaque IDs.
use crate::{Shared, err, license};
use pk_photo_core::{metadata, names, preview, publish_with_metadata, real_dir, subfolder};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tauri::Manager;
use tempfile::NamedTempFile;

static INTERACTIVE_READS: AtomicUsize = AtomicUsize::new(0);

struct InteractiveGuard;
impl InteractiveGuard {
    fn enter() -> Self {
        INTERACTIVE_READS.fetch_add(1, Ordering::AcqRel);
        Self
    }
}
impl Drop for InteractiveGuard {
    fn drop(&mut self) {
        INTERACTIVE_READS.fetch_sub(1, Ordering::AcqRel);
    }
}

// Yield briefly to interactive preview loads without starving background export jobs.
fn yield_for_interactive() {
    for _ in 0..25 {
        if INTERACTIVE_READS.load(Ordering::Acquire) == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

const BASIC: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"];
const RAW: &[&str] = &[
    "dng", "arw", "cr2", "cr3", "nef", "orf", "rw2", "raf", "srw",
];
pub type Catalog = BTreeMap<String, PathBuf>;
pub enum Destination {
    Folder(PathBuf),
    Source,
}

fn catalog(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_local_data_dir().map_err(err)?;
    fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir.join("photos.json"))
}

fn read(path: &Path) -> Result<Catalog, String> {
    match fs::File::open(path) {
        Ok(file) => serde_json::from_reader(io::BufReader::new(file)).map_err(err),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Catalog::new()),
        Err(e) => Err(err(e)),
    }
}

fn lookup(app: &tauri::AppHandle, state: &Shared<'_>, id: &str) -> Result<PathBuf, String> {
    let path = {
        let mut session = state.lock().map_err(err)?;
        if session.catalog.is_none() {
            session.catalog = Some(read(&catalog(app)?)?);
        }
        session
            .catalog
            .as_ref()
            .and_then(|map| map.get(id))
            .cloned()
            .ok_or("Select the source again")?
    };
    if !path.is_absolute() || !path.symlink_metadata().map_err(err)?.is_file() {
        return Err("Source unavailable".into());
    }
    Ok(path)
}

fn check(state: &Shared<'_>) -> Result<(), String> {
    license::require()?;
    if !state.lock().map_err(err)?.ready {
        return Err("Unavailable".into());
    }
    Ok(())
}

pub fn register_paths(
    app: &tauri::AppHandle,
    state: &Shared<'_>,
    paths: &[PathBuf],
) -> Result<Vec<Value>, String> {
    let path = catalog(app)?;
    let mut session = state.lock().map_err(err)?;
    let mut map = read(&path)?;
    let mut records = vec![];
    for p in paths {
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid name")?;
        let id = uuid::Uuid::new_v4().to_string();
        map.insert(id.clone(), p.to_owned());
        records.push(json!({"id":id,"name":name}));
    }
    let mut tmp = NamedTempFile::new_in(path.parent().ok_or("No catalog folder")?).map_err(err)?;
    serde_json::to_writer(&mut tmp, &map).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(path).map_err(err)?;
    session.catalog = Some(map);
    Ok(records)
}

#[tauri::command]
pub async fn choose_images(app: tauri::AppHandle, state: Shared<'_>) -> Result<Vec<Value>, String> {
    check(&state)?;
    let mut types = BASIC.to_vec();
    if cfg!(windows) {
        types.extend_from_slice(RAW)
    }
    let Some(files) = rfd::AsyncFileDialog::new()
        .add_filter("PK-Foto", &types)
        .pick_files()
        .await
    else {
        return Ok(vec![]);
    };
    check(&state)?;
    let paths: Vec<PathBuf> = files.into_iter().map(|f| f.path().to_owned()).collect();
    register_paths(&app, &state, &paths)
}

#[tauri::command]
pub fn clear_images(app: tauri::AppHandle, state: Shared<'_>) -> Result<(), String> {
    check(&state)?;
    let mut session = state.lock().map_err(err)?;
    session.catalog = None;
    match fs::remove_file(catalog(&app)?) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(err(e)),
        _ => Ok(()),
    }
}

#[tauri::command]
pub async fn read_image(
    app: tauri::AppHandle,
    state: Shared<'_>,
    id: String,
    priority: Option<String>,
) -> Result<tauri::ipc::Response, String> {
    check(&state)?;
    let path = lookup(&app, &state, &id)?;
    let background = priority.as_deref() == Some("background");
    let bytes = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let _interactive = if background {
            yield_for_interactive();
            None
        } else {
            Some(InteractiveGuard::enter())
        };
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        #[cfg(windows)]
        if RAW.contains(&ext.as_str()) {
            return crate::raw::decode(&path);
        }
        if !BASIC.contains(&ext.as_str()) {
            return Err("Unsupported format".into());
        }
        let mut bytes = Vec::new();
        const LIMIT: u64 = 512 * 1024 * 1024;
        fs::File::open(path)
            .map_err(err)?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if bytes.len() as u64 > LIMIT {
            return Err("Image too large".into());
        }
        preview(bytes)
    })
    .await
    .map_err(err)??;
    check(&state)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn choose_output(
    state: Shared<'_>,
    source: Option<bool>,
    subfolder: Option<bool>,
) -> Result<bool, String> {
    check(&state)?;
    state.lock().map_err(err)?.output = None;
    let dest = if source == Some(true) {
        Destination::Source
    } else {
        let Some(dir) = rfd::AsyncFileDialog::new().pick_folder().await else {
            return Ok(false);
        };
        real_dir(dir.path())?;
        Destination::Folder(if subfolder == Some(true) {
            pk_photo_core::subfolder(dir.path())?
        } else {
            dir.path().to_owned()
        })
    };
    check(&state)?;
    state.lock().map_err(err)?.output = Some(dest);
    Ok(true)
}

fn decode_stem(hex: &str) -> Result<String, String> {
    if hex.len() > 2040 || hex.len() % 2 != 0 || !hex.is_ascii() {
        return Err("Invalid name".into());
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    String::from_utf8(bytes).map_err(err)
}

#[tauri::command(async)]
pub fn export(
    app: tauri::AppHandle,
    state: Shared<'_>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    check(&state)?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Invalid body".into());
    };
    let header = |key: &str| request.headers().get(key).and_then(|s| s.to_str().ok());
    let source = header("x-source")
        .filter(|s| !s.is_empty())
        .map(|id| lookup(&app, &state, id))
        .transpose()?;
    let stem = match source.as_ref() {
        Some(p) => names::stem(
            p.file_name()
                .and_then(|s| s.to_str())
                .ok_or("Invalid source name")?,
        )
        .to_owned(),
        None => decode_stem(header("x-name").ok_or("Missing name")?)?,
    };
    names::safe_name(&stem)?;
    let dir = match state
        .lock()
        .map_err(err)?
        .output
        .as_ref()
        .ok_or("Select an output folder")?
    {
        Destination::Folder(path) => path.clone(),
        Destination::Source => subfolder(
            source
                .as_ref()
                .and_then(|p| p.parent())
                .ok_or("Missing source")?,
        )?,
    };
    if header("x-face-mau") == Some("1") {
        pk_photo_core::publish_face(&dir, &stem, data)?;
    } else {
        yield_for_interactive();
        let source_meta = source
            .as_deref()
            .map(metadata::extract_metadata_from_path);
        publish_with_metadata(&dir, &stem, data, header("x-format"), source_meta.as_ref())?;
    }
    Ok(())
}
