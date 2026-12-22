mod hardware;
mod license;
mod media;
#[cfg(windows)]
mod raw;
#[cfg(not(debug_assertions))]
use sha2::{Digest, Sha256};
#[cfg(not(debug_assertions))]
use std::{fs, io::Write};
use std::{path::PathBuf, sync::Mutex, time::Duration};
use tauri::Manager;
use tauri::State;
use tauri_plugin_updater::UpdaterExt;

#[derive(Default)]
struct Session {
    ready: bool,
    catalog: Option<media::Catalog>,
    checked: Option<std::time::Instant>,
    output: Option<media::Destination>,
}
type Shared<'a> = State<'a, Mutex<Session>>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
async fn check_version(
    app: tauri::AppHandle,
    state: Shared<'_>,
    install: bool,
) -> Result<bool, String> {
    if cfg!(debug_assertions) {
        return Ok(false);
    }
    let result = app
        .updater_builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(err)?
        .check()
        .await;
    {
        let mut session = state.lock().map_err(err)?;
        if matches!(result, Ok(None)) {
            session.checked = Some(std::time::Instant::now());
        } else {
            session.checked = None;
            session.ready = false;
        }
    }
    if let Some(update) = result.map_err(err)? {
        if install {
            update
                .download_and_install(|_, _| {}, || {})
                .await
                .map_err(err)?;
            app.restart();
        }
        return Ok(true);
    }
    Ok(false)
}

#[cfg(debug_assertions)]
async fn colors(_: PathBuf) -> Result<String, String> {
    Ok(include_str!("../../cdn/dev.json").to_owned())
}
#[cfg(not(debug_assertions))]
async fn colors(root: PathBuf) -> Result<String, String> {
    let hash = env!("PK_PACK_HASH");

    fs::create_dir_all(&root).map_err(err)?;
    let path = root.join(hash);
    let valid = |b: &[u8]| format!("{:x}", Sha256::digest(b)) == hash;
    if let Ok(data) = fs::read(&path) {
        if valid(&data) {
            if let Some(app_data) = root.parent() {
                let _ = pk_photo_core::cleanup::clean_app_data_caches(app_data, &[hash], &[]);
            }
            return String::from_utf8(data).map_err(err);
        }
    }
    let url = format!("{}/{}.json", env!("PK_CDN"), hash);
    let mut response = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(err)?
        .get(url)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let mut data = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(err)? {
        if data.len() + bytes.len() > 1024 * 1024 {
            return Err("Invalid pack size".into());
        }
        data.extend_from_slice(&bytes);
    }
    if !valid(&data) {
        return Err("Invalid pack digest".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&root).map_err(err)?;
    tmp.write_all(&data).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(path).map_err(err)?;
    if let Some(app_data) = root.parent() {
        // Prune superseded packs, unused models, staging leftovers and empty cache dirs
        // only after the active version's pack is verified and persisted on disk.
        let _ = pk_photo_core::cleanup::clean_app_data_caches(app_data, &[hash], &[]);
    }
    String::from_utf8(data).map_err(err)
}

#[tauri::command]
async fn initialize(app: tauri::AppHandle, state: Shared<'_>) -> Result<Option<String>, String> {
    // The UI already checked updates immediately before activation.
    let recent = state
        .lock()
        .map_err(err)?
        .checked
        .is_some_and(|t| t.elapsed() < Duration::from_secs(30));
    if !recent && check_version(app.clone(), state.clone(), false).await? {
        return Ok(None);
    }
    license::require()?;
    let data = colors(app.path().app_local_data_dir().map_err(err)?.join("packs")).await?;
    license::require()?;
    state.lock().map_err(err)?.ready = true;
    Ok(Some(data))
}
pub fn run() {
    #[cfg(all(windows, not(debug_assertions)))]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--prepare-packs")) {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else {
            std::process::exit(1)
        };
        let root = PathBuf::from(local)
            .join("app.pkfoto.desktop")
            .join("packs");
        let result = tauri::async_runtime::block_on(colors(root));
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    let builder = tauri::Builder::default();
    #[cfg(not(debug_assertions))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .manage(Mutex::new(Session::default()))
        .invoke_handler(tauri::generate_handler![
            initialize,
            check_version,
            license::authorize,
            hardware::hardware_snapshot,
            media::choose_images,
            media::read_image,
            media::clear_images,
            media::choose_output,
            media::export
        ])
        .run(tauri::generate_context!())
        .expect("PK-Foto startup failed");
}
