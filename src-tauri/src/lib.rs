mod ai;
mod camera;
#[cfg(windows)]
mod download;
mod hardware;
mod license;
mod media;
#[cfg(windows)]
mod raw;
#[cfg(not(debug_assertions))]
use pk_photo_core::packs;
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
async fn colors(_root: PathBuf) -> Result<String, String> {
    #[cfg(windows)]
    match download::colors(&_root).await {
        Ok(data) => return Ok(data),
        Err(e) => eprintln!("Staging color pack unavailable: {e}"),
    }
    Ok(include_str!("../../cdn/dev.json").to_owned())
}
#[cfg(not(debug_assertions))]
async fn colors(app_data: PathBuf) -> Result<String, String> {
    #[cfg(windows)]
    if download::enabled() {
        return download::colors(&app_data).await;
    }
    let hash = env!("PK_PACK_HASH");
    const MAX_PACK_BYTES: usize = 1024 * 1024;
    if let Some(data) =
        packs::try_read_cached_pack(&app_data, "packs", hash, MAX_PACK_BYTES).map_err(err)?
    {
        let _ = packs::finalize_after_verify(&app_data, &[hash], &[]);
        return String::from_utf8(data).map_err(err);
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
    let mut writer =
        packs::PackWriter::create(&app_data, "packs", hash, MAX_PACK_BYTES).map_err(err)?;
    while let Some(bytes) = response.chunk().await.map_err(err)? {
        writer.write_chunk(&bytes).map_err(err)?;
    }
    let path = writer.finish_and_persist(hash).map_err(err)?;
    let data = std::fs::read(&path).map_err(err)?;
    let _ = packs::finalize_after_verify(&app_data, &[hash], &[]);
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
    #[cfg(windows)]
    let _ = download::APP.set(app.clone());
    let root = app.path().app_local_data_dir().map_err(err)?;
    #[cfg(all(windows, debug_assertions))]
    let root = download::cache_root(root);
    let data = colors(root.clone()).await?;
    license::require()?;
    state.lock().map_err(err)?.ready = true;
    #[cfg(windows)]
    {
        if download::enabled() {
            tauri::async_runtime::spawn(async move {
                let result = download::runtime(&root).await;
                download::finished(result.is_ok());
                match result {
                    Ok(dir) => {
                        let _ = pk_photo_core::ultra::RUNTIME_DIR.set(dir);
                    }
                    Err(e) => eprintln!("Using local runtime: {e}"),
                }
                ai::preload();
            });
        } else {
            ai::preload();
        }
    }
    Ok(Some(data))
}
#[cfg(any(windows, all(target_os = "macos", not(debug_assertions))))]
fn prepare_packs_app_data(identifier: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join(identifier))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(identifier)
        })
    }
}

pub fn run() {
    let context = tauri::generate_context!();
    #[cfg(any(windows, all(target_os = "macos", not(debug_assertions))))]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--prepare-packs")) {
        let Some(app_data) = prepare_packs_app_data(&context.config().identifier) else {
            std::process::exit(1)
        };
        let result = tauri::async_runtime::block_on(async {
            #[cfg(windows)]
            if download::enabled() {
                let app_data = download::cache_root(app_data);
                download::colors(&app_data).await?;
                download::runtime(&app_data).await?;
                download::prepare_models(&app_data).await?;
                return Ok::<(), String>(());
            }
            colors(app_data).await.map(|_| ())
        });
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    let builder = tauri::Builder::default();
    #[cfg(all(debug_assertions, windows))]
    let builder = if std::env::var_os("PK_MODEL_UI_TEST").is_some()
        && !download::cache_root(PathBuf::new()).as_os_str().is_empty()
    {
        builder
            .setup(|app| {
                use tauri::Listener;
                let handle = app.handle().clone();
                app.listen("qa-model", move |e| {
                    let msg = serde_json::from_str::<String>(e.payload()).unwrap_or_default();
                    eprintln!("Model QA {msg}");
                    if msg.starts_with("PASS ") || msg.starts_with("FAIL ") {
                        handle.exit(if msg.starts_with("PASS ") { 0 } else { 1 });
                    }
                });
                Ok(())
            })
            .on_page_load(|window, payload| {
                if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                    if std::env::var_os("PK_RETOUCH_BENCH").is_some() {
                        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("../artifacts/ai/sample.jpg");
                        let sample = std::fs::read(path).expect("sample.jpg");
                        let script = include_str!("../../tests/retouch-webview.js");
                        window.eval(format!("{script}({sample:?})")).unwrap();
                    } else {
                        window
                            .eval(include_str!("../../tests/models-webview.js"))
                            .unwrap();
                    }
                }
            })
    } else {
        builder
    };
    #[cfg(not(debug_assertions))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .manage(Mutex::new(Session::default()))
        .manage(ai::AiState::default())
        .manage(camera::CameraState::default())
        .invoke_handler(tauri::generate_handler![
            initialize,
            check_version,
            license::authorize,
            hardware::hardware_snapshot,
            ai::ai_runtime_status,
            ai::ai_detect_faces,
            ai::ai_analyze_portrait,
            ai::ai_retouch_frame,
            ai::ai_set_custom_bg,
            ai::ai_clear_analysis,
            ai::portrait_assets,
            ai::ai_cancel_load,
            ai::ai_invalidate_gpu,
            camera::camera_connect_folder,
            camera::camera_disconnect,
            camera::camera_status,
            camera::camera_poll,
            media::choose_images,
            media::read_image,
            media::clear_images,
            media::choose_output,
            media::export
        ])
        .run(context)
        .expect("PK-Foto startup failed");
}
