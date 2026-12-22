#[cfg(not(debug_assertions))]
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::PathBuf, sync::Mutex, time::Duration};
#[cfg(not(debug_assertions))]
use tauri::Manager;
use tauri::State;
use tauri_plugin_updater::UpdaterExt;

#[derive(Default)]
struct Session {
    ready: bool,
    output: Option<PathBuf>,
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
    if !matches!(result, Ok(None)) {
        state.lock().map_err(err)?.ready = false;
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
async fn colors(_: &tauri::AppHandle) -> Result<String, String> {
    Ok(include_str!("../../cdn/dev.json").to_owned())
}
#[cfg(not(debug_assertions))]
async fn colors(app: &tauri::AppHandle) -> Result<String, String> {
    let hash = env!("PK_PACK_HASH");
    let root = app.path().app_local_data_dir().map_err(err)?.join("packs");
    fs::create_dir_all(&root).map_err(err)?;
    let path = root.join(hash);
    let valid = |b: &[u8]| format!("{:x}", Sha256::digest(b)) == hash;
    if let Ok(data) = fs::read(&path) {
        if valid(&data) {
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
    fs::write(path, &data).map_err(err)?;
    String::from_utf8(data).map_err(err)
}

#[tauri::command]
async fn initialize(app: tauri::AppHandle, state: Shared<'_>) -> Result<Option<String>, String> {
    if check_version(app.clone(), state.clone(), false).await? {
        return Ok(None);
    }
    let data = colors(&app).await?;
    state.lock().map_err(err)?.ready = true;
    Ok(Some(data))
}
#[tauri::command]
async fn choose_output(state: Shared<'_>) -> Result<bool, String> {
    if !state.lock().map_err(err)?.ready {
        return Err("Unavailable".into());
    }
    let dir = rfd::AsyncFileDialog::new()
        .pick_folder()
        .await
        .map(|p| p.path().to_owned());
    let ok = dir.is_some();
    state.lock().map_err(err)?.output = dir;
    Ok(ok)
}
#[tauri::command]
fn export(state: Shared<'_>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Invalid body".into());
    };
    if !data.starts_with(&[255, 216, 255]) {
        return Err("Expected JPEG".into());
    }
    let name = request
        .headers()
        .get("x-name")
        .ok_or("Missing name")?
        .to_str()
        .map_err(err)?;
    let bytes = name.as_bytes();
    if bytes.len() > 512 || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return Err("Invalid name".into());
    }
    let decoded = bytes
        .chunks_exact(2)
        .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
        .collect();
    let stem: String = String::from_utf8(decoded)
        .map_err(err)?
        .chars()
        .filter(|c| c.is_alphanumeric() || " _-".contains(*c))
        .take(55)
        .collect();
    let session = state.lock().map_err(err)?;
    if !session.ready {
        return Err("Unavailable".into());
    }
    let dir = session.output.as_ref().ok_or("Select a folder")?;
    for i in 1..=9999 {
        let path = dir.join(format!("PK-{}-{i}.jpg", stem.trim()));
        match fs::File::create_new(&path) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(data) {
                    drop(f);
                    let _ = fs::remove_file(path);
                    return Err(err(e));
                }
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(err(e)),
        }
    }
    Err("Too many copies".into())
}

pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(not(debug_assertions))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .manage(Mutex::new(Session::default()))
        .invoke_handler(tauri::generate_handler![
            initialize,
            check_version,
            choose_output,
            export
        ])
        .run(tauri::generate_context!())
        .expect("PK-Foto startup failed");
}
