//! Online license gate. A renewable lease lives only in native process memory.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

static VALID_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
static CHECKING: AtomicBool = AtomicBool::new(false);

pub fn require() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let deadline = VALID_UNTIL.lock().map_err(|_| "unavailable")?;
    if deadline.is_some_and(|t| Instant::now() < t) {
        Ok(())
    } else {
        Err("required".into())
    }
}

struct RequestGuard;
impl Drop for RequestGuard {
    fn drop(&mut self) {
        CHECKING.store(false, Ordering::Release);
    }
}

#[tauri::command]
pub async fn authorize(app: tauri::AppHandle, key: Option<String>) -> Result<u64, String> {
    if cfg!(debug_assertions) {
        return Ok(900_000);
    }
    if CHECKING.swap(true, Ordering::Acquire) {
        return Err("busy".into());
    }
    let _guard = RequestGuard;
    let result = validate(app, key).await;
    let mut deadline = VALID_UNTIL.lock().map_err(|_| "unavailable")?;
    *deadline = result.as_ref().ok().copied();
    let ms = result?
        .saturating_duration_since(Instant::now())
        .as_millis() as u64;
    if ms == 0 {
        return Err("expired".into());
    }
    Ok(ms)
}

#[cfg(not(windows))]
async fn validate(_: tauri::AppHandle, _: Option<String>) -> Result<Instant, String> {
    // The macOS device credential adapter is pending.
    Err("device".into())
}

#[cfg(windows)]
async fn validate(app: tauri::AppHandle, key: Option<String>) -> Result<Instant, String> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
    use serde_json::{Value, json};
    use std::{fs, time::Duration};
    use tauri::Manager;
    let dir = app.path().app_local_data_dir().map_err(|_| "device")?;
    let file = dir.join("license.id");
    let saved = fs::read_to_string(&file).ok();
    if key.is_none() && saved.is_none() {
        return Err("required".into());
    }
    if key.as_ref().is_some_and(|s| s.len() > 100) {
        return Err("invalid".into());
    }

    let origin = option_env!("PK_LICENSE_URL")
        .or(if cfg!(debug_assertions) {
            Some("http://127.0.0.1:8787")
        } else {
            None
        })
        .ok_or("unavailable")?
        .trim_end_matches('/');
    let local = cfg!(debug_assertions) && origin == "http://127.0.0.1:8787";
    let client = reqwest::Client::builder()
        .https_only(!local)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "unavailable")?;
    let post = async |route: &str, body: Value| -> Result<Value, String> {
        let res = client
            .post(format!("{origin}/v1/{route}"))
            .json(&body)
            .send()
            .await
            .map_err(|_| "unavailable")?;
        let status = res.status();
        let reply: Value = res.json().await.map_err(|_| "unavailable")?;
        if status != reqwest::StatusCode::OK {
            return Err(match reply["error"].as_str() {
                Some(e @ ("invalid" | "revoked" | "expired" | "bound")) => e,
                _ => "unavailable",
            }
            .into());
        }
        Ok(reply)
    };

    let device = windows_key::open(key.is_some())?;
    let proof = post(
        "challenge",
        json!({"key":key,"id":saved,"device":b64.encode(device.public()?)}),
    )
    .await?;
    let nonce = proof["nonce"]
        .as_str()
        .filter(|s| s.len() == 43 && b64.decode(s).is_ok())
        .ok_or("unavailable")?;
    let signature = device.sign(format!("PK-Foto license v1\n{nonce}").as_bytes())?;
    // Count network time against the lease, so a delayed response cannot extend access.
    let start = Instant::now();
    let reply = post(
        "finish",
        json!({"nonce":nonce,"signature":b64.encode(signature)}),
    )
    .await?;
    let ttl = reply["ttl"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= 900_000)
        .ok_or("unavailable")?;
    let id = reply["id"]
        .as_str()
        .filter(|s| s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .ok_or("unavailable")?;
    if saved.as_deref() != Some(id) {
        fs::create_dir_all(dir).map_err(|_| "device")?;
        fs::write(file, id).map_err(|_| "device")?;
    }
    Ok(start + Duration::from_millis(ttl))
}

#[cfg(windows)]
mod windows_key {
    use sha2::{Digest, Sha256};
    use std::ptr::null;
    use windows_sys::{
        Win32::Security::Cryptography::*,
        core::{PCWSTR, w},
    };

    struct Handle(usize);
    impl Drop for Handle {
        fn drop(&mut self) {
            if self.0 != 0 {
                // SAFETY: This handle was obtained from CNG and has exactly one owner.
                unsafe {
                    NCryptFreeObject(self.0);
                }
            }
        }
    }
    pub struct Device {
        key: Handle,
        _provider: Handle,
    }

    fn check(code: i32) -> Result<(), String> {
        if code == 0 {
            Ok(())
        } else {
            Err("device".into())
        }
    }

    fn credential(provider: PCWSTR, create: bool, name: PCWSTR) -> Result<Device, String> {
        let mut store = Handle(0);
        let mut key = Handle(0);
        // SAFETY: Names are NUL-terminated constants or null for an ephemeral test key. CNG writes only to owned handles.
        unsafe {
            check(NCryptOpenStorageProvider(&mut store.0, provider, 0))?;
            if create {
                check(NCryptCreatePersistedKey(
                    store.0,
                    &mut key.0,
                    NCRYPT_ECDSA_P256_ALGORITHM,
                    name,
                    0,
                    0,
                ))?;
                check(NCryptFinalizeKey(key.0, NCRYPT_SILENT_FLAG))?;
            } else {
                check(NCryptOpenKey(
                    store.0,
                    &mut key.0,
                    name,
                    0,
                    NCRYPT_SILENT_FLAG,
                ))?;
            }
        }
        Ok(Device {
            key,
            _provider: store,
        })
    }

    pub fn open(allow_create: bool) -> Result<Device, String> {
        // Reuse a registered software credential even if a TPM has since become available.
        for create in [false, true] {
            if create && !allow_create {
                break;
            }
            for provider in [MS_PLATFORM_CRYPTO_PROVIDER, MS_KEY_STORAGE_PROVIDER] {
                if let Ok(device) = credential(provider, create, w!("PK-Foto Device v1")) {
                    return Ok(device);
                }
            }
        }
        Err("device".into())
    }

    impl Device {
        pub fn public(&self) -> Result<[u8; 64], String> {
            let mut blob = [0u8; 72];
            let mut written = 0;
            // SAFETY: CNG receives a valid key and the exact length of a writable slice.
            unsafe {
                check(NCryptExportKey(
                    self.key.0,
                    0,
                    BCRYPT_ECCPUBLIC_BLOB,
                    null(),
                    blob.as_mut_ptr(),
                    72,
                    &mut written,
                    0,
                ))?;
            }
            if written != 72
                || blob[..4] != BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()
                || blob[4..8] != 32u32.to_le_bytes()
            {
                return Err("device".into());
            }
            let mut coords = [0; 64];
            coords.copy_from_slice(&blob[8..]);
            Ok(coords)
        }
        pub fn sign(&self, message: &[u8]) -> Result<[u8; 64], String> {
            let digest = Sha256::digest(message);
            let mut signature = [0u8; 64];
            let mut written = 0;
            // SAFETY: The hash and signature buffers remain alive and use exact lengths.
            unsafe {
                check(NCryptSignHash(
                    self.key.0,
                    null(),
                    digest.as_ptr(),
                    32,
                    signature.as_mut_ptr(),
                    64,
                    &mut written,
                    NCRYPT_SILENT_FLAG,
                ))?;
            }
            if written != 64 {
                return Err("device".into());
            }
            Ok(signature)
        }
    }

    #[test]
    fn ephemeral_key_signs_a_challenge_without_persisting_user_data() {
        let device = credential(MS_KEY_STORAGE_PROVIDER, true, null()).unwrap();
        assert_ne!(device.public().unwrap(), [0; 64]);
        let message = b"PK-Foto license v1\ntest nonce";
        let signature = device.sign(message).unwrap();
        let digest = Sha256::digest(message);
        // SAFETY: The key, signature and hash remain valid for the entire CNG call.
        unsafe {
            check(NCryptVerifySignature(
                device.key.0,
                null(),
                digest.as_ptr(),
                32,
                signature.as_ptr(),
                64,
                0,
            ))
            .unwrap();
        }
    }
}
