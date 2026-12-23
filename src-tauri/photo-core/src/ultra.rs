use crate::portrait::FaceRegion;
use ort::{ep, session::Session, value::Tensor};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::OnceLock};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const FACE_HASH: &str = "34CD7E60AEFF28744C657DE7A3DC64E872D506741DE66987F3426F2B79F88017";
pub const LANDMARK_HASH: &str = "8BBB907FAEBA5F2AC14C4ED4F9D64CD061C3EEA3C1EE12B19E1780FCF4451425";
pub struct Detector {
    session: Session,
    landmark: Option<Session>,
    pub gpu: bool,
}

fn verified(dir: &Path, name: &str, hash: &str) -> Result<Vec<u8>> {
    let bytes = fs::read(dir.join(name))?;
    if format!("{:X}", Sha256::digest(&bytes)) != hash {
        return Err(format!("Invalid {name}").into());
    }
    Ok(bytes)
}
pub static MODEL_CACHE: OnceLock<std::path::PathBuf> = OnceLock::new();
fn weight(dir: &Path, name: &str, hash: &str) -> Result<Vec<u8>> {
    if let Some(cache) = MODEL_CACHE.get() {
        let key = hash.to_ascii_lowercase();
        if let Ok(data) = verified(cache, &key, hash) {
            return Ok(data);
        }
    }
    verified(dir, name, hash)
}
impl Detector {
    pub fn new(dir: &Path, gpu: bool, profile: bool) -> Result<Self> {
        static READY: OnceLock<std::result::Result<ort::environment::Environment, String>> =
            OnceLock::new();
        let model = weight(dir, "face.onnx", FACE_HASH)?;
        let env = READY
            .get_or_init(|| init(dir).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(String::clone)?;
        let mut b = Session::builder(env)?
            .with_log_level(ort::logging::LogLevel::Error)?
            .with_memory_pattern(false)?
            .with_parallel_execution(false)?;
        if gpu {
            b = b.with_execution_providers([ep::DirectML::default()
                .with_device_id(0)
                .build()
                .error_on_failure()])?;
        }
        if profile {
            b = b.with_profiling(dir.join(if gpu { "gpu" } else { "cpu" }))?;
        }
        let session = b.commit_from_memory(&model)?;
        let landmark = if dir.join("landmark.onnx").is_file()
            || MODEL_CACHE
                .get()
                .is_some_and(|p| p.join(LANDMARK_HASH.to_ascii_lowercase()).is_file())
        {
            let bytes = weight(dir, "landmark.onnx", LANDMARK_HASH)?;
            if profile {
                b = b.with_profiling(dir.join(if gpu { "points_gpu" } else { "points_cpu" }))?;
            }
            Some(b.commit_from_memory(&bytes)?)
        } else {
            None
        };
        Ok(Self {
            session,
            landmark,
            gpu,
        })
    }
    pub fn finish_profile(&mut self) -> Result<String> {
        Ok(self.session.end_profiling()?)
    }
    pub fn detect(&mut self, data: &[u8], w: u32, h: u32) -> Result<Vec<FaceRegion>> {
        if !(1..=2048).contains(&w)
            || !(1..=2048).contains(&h)
            || data.len() != w as usize * h as usize * 4
        {
            return Err("Invalid frame".into());
        }
        let im = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, data).ok_or("frame")?;
        let resized = image::imageops::resize(&im, 320, 240, image::imageops::FilterType::Triangle);
        let mut input = vec![0f32; 3 * 76800];
        for (i, p) in resized.pixels().enumerate() {
            for c in 0..3 {
                input[c * 76800 + i] = (p[c] as f32 - 127.) / 128.;
            }
        }
        let out = self
            .session
            .run(ort::inputs![Tensor::from_array(([1, 3, 240, 320], input))?])?;
        let (_, scores) = out["scores"].try_extract_tensor::<f32>()?;
        let (_, boxes) = out["boxes"].try_extract_tensor::<f32>()?;
        let mut faces: Vec<FaceRegion> = scores
            .chunks_exact(2)
            .zip(boxes.chunks_exact(4))
            .filter(|(s, _)| s[1] >= 0.75)
            .filter_map(|(s, b)| {
                let x = b[0].clamp(0., 1.);
                let y = b[1].clamp(0., 1.);
                let w = b[2].min(1.) - x;
                let h = b[3].min(1.) - y;
                (w > 0. && h > 0.).then_some(FaceRegion {
                    x,
                    y,
                    w,
                    h,
                    confidence: s[1],
                })
            })
            .collect();
        faces.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
        let mut keep: Vec<FaceRegion> = vec![];
        for a in faces {
            if keep.iter().any(|b| {
                let dx = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                let dy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                let area = dx.max(0.) * dy.max(0.);
                area > 0.3 * (a.w * a.h + b.w * b.h - area)
            }) {
                continue;
            }
            keep.push(a);
            if keep.len() == 32 {
                break;
            }
        }
        Ok(keep)
    }
}
pub static RUNTIME_DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
fn init(dir: &Path) -> Result<ort::environment::Environment> {
    let dir = RUNTIME_DIR.get().map(|p| p.as_path()).unwrap_or(dir);
    verify_runtime(dir)?;
    Ok(ort::init_from(dir.join("onnxruntime.dll"))?.build()?)
}
pub fn verify_runtime(dir: &Path) -> Result<()> {
    verified(
        dir,
        "onnxruntime.dll",
        "3345DE4DC2BB7A71ED615E711DB3BB47B532B1E1E3CA9B3AAE4EB6E02E286DD2",
    )?;
    verified(
        dir,
        "DirectML.dll",
        "9F7D19AB3BEC5488BBCD572942C202C8AD2CD23D4F6ECF00000A2200E574B6C9",
    )?;
    verified(
        dir,
        "onnxruntime_providers_shared.dll",
        "0C97B41D3C76F5CCC00C79D7AFC4A2BD654544F78CE8BC1D6739FF71059E5843",
    )?;
    Ok(())
}

// DirectML device 0 uses DXGI enumeration order.
pub fn local_memory() -> Option<(u64, u64)> {
    use windows::{Win32::Graphics::Dxgi::*, core::Interface};
    // SAFETY: All COM references and the output buffer live through the query.
    unsafe {
        let factory = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
        let adapter = factory
            .EnumAdapters1(0)
            .ok()?
            .cast::<IDXGIAdapter3>()
            .ok()?;
        let mut m = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        adapter
            .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut m)
            .ok()?;
        Some((m.CurrentUsage, m.Budget))
    }
}
impl Detector {
    pub fn warm(&mut self) -> Result<()> {
        let frame = vec![0; 320 * 240 * 4];
        self.detect(&frame, 320, 240)?;
        self.points(
            &frame,
            320,
            240,
            &FaceRegion {
                x: 0.25,
                y: 0.25,
                w: 0.5,
                h: 0.5,
                confidence: 1.,
            },
        )?;
        Ok(())
    }
    pub fn point_profile(&mut self) -> Result<Option<String>> {
        Ok(self
            .landmark
            .as_mut()
            .map(|s| s.end_profiling())
            .transpose()?)
    }
    pub fn points(&mut self, data: &[u8], w: u32, h: u32, f: &FaceRegion) -> Result<Vec<[f32; 2]>> {
        let Some(s) = self.landmark.as_mut() else {
            return Ok(vec![]);
        };
        if !(1..=2048).contains(&w)
            || !(1..=2048).contains(&h)
            || data.len() != w as usize * h as usize * 4
        {
            return Err("invalid frame".into());
        }
        let side = (f.w * w as f32).max(f.h * h as f32) * 1.1;
        let x = (f.x + f.w / 2.) * w as f32 - side / 2.;
        let y = (f.y + f.h / 2.) * h as f32 - side / 2.;
        let mut input = vec![0f32; 3 * 112 * 112];
        for j in 0..112 {
            for i in 0..112 {
                let px = (x + (i as f32 + 0.5) * side / 112.).clamp(0., (w - 1) as f32) as usize;
                let py = (y + (j as f32 + 0.5) * side / 112.).clamp(0., (h - 1) as f32) as usize;
                for c in 0..3 {
                    input[c * 112 * 112 + j * 112 + i] =
                        data[4 * (py * w as usize + px) + 2 - c] as f32 / 255.;
                }
            }
        }
        let out = s.run(ort::inputs![Tensor::from_array(([1, 3, 112, 112], input))?])?;
        let (_, v) = out[1].try_extract_tensor::<f32>()?;
        if v.len() != 212 || v.iter().any(|n| !n.is_finite()) {
            return Err("invalid landmarks".into());
        }
        Ok(v.chunks_exact(2)
            .map(|p| {
                [
                    ((x + p[0] * side) / w as f32).clamp(0., 1.),
                    ((y + p[1] * side) / h as f32).clamp(0., 1.),
                ]
            })
            .collect())
    }
}

pub fn can_preload(memory: Option<(u64, u64)>) -> bool {
    memory.is_some_and(|(used, budget)| budget.saturating_sub(used) >= 256 * 1024 * 1024)
}

pub fn should_release(gpu: bool, idle_secs: u64, memory: Option<(u64, u64)>) -> bool {
    idle_secs >= 120
        || (gpu
            && memory.is_some_and(|(used, budget)| budget.saturating_sub(used) < 128 * 1024 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_pressure_and_idle() {
        let mb = 1024 * 1024;
        assert!(can_preload(Some((0, 256 * mb))));
        assert!(!can_preload(None));
        assert!(!can_preload(Some((1, 256 * mb))));
        assert!(!should_release(true, 119, Some((128 * mb, 256 * mb))));
        assert!(should_release(true, 0, Some((129 * mb, 256 * mb))));
        assert!(should_release(true, 0, Some((300 * mb, 256 * mb))));
        assert!(!should_release(false, 0, Some((300 * mb, 256 * mb))));
        assert!(should_release(false, 120, None));
    }
}

#[test]
#[ignore = "requires original LK Magic files and verified Windows runtime"]
fn probe_lk_models() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = project.join("../LK Magic-WIN/resources/conf/model");
    let env = init(&project.join("artifacts/ai")).unwrap();
    let probe = |data: &[u8]| {
        Session::builder(&env)
            .unwrap()
            .commit_from_memory(data)
            .map(|_| ())
    };
    probe(&fs::read(project.join("artifacts/ai/face.onnx")).unwrap()).unwrap();
    let mut counts = std::collections::BTreeMap::new();
    let mut headers = std::collections::BTreeMap::new();
    let mut possible_flatbuffers = 0;
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if !path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("model_")
        {
            continue;
        }
        let data = fs::read(&path).unwrap();
        // Plain FlatBuffers must point to a root table inside the file.
        if let Some(prefix) = data.get(..4) {
            let header: [u8; 4] = prefix.try_into().unwrap();
            *headers.entry(header).or_insert(0usize) += 1;
            let offset = u32::from_le_bytes(header) as usize;
            if offset >= 4 && offset <= data.len() - 4 {
                possible_flatbuffers += 1;
            }
        }
        let status = match probe(&data) {
            Ok(()) => {
                eprintln!("Loaded {path:?}");
                "loaded".to_owned()
            }
            Err(e) => e.to_string(),
        };
        *counts.entry(status).or_insert(0usize) += 1;
    }
    eprintln!(
        "ONNX: {counts:?}, headers: {headers:02X?}, possible plain FlatBuffers: {possible_flatbuffers}"
    );
    assert_eq!(counts.values().sum::<usize>(), 94);
}
