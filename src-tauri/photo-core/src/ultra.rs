use crate::portrait::FaceRegion;
use ort::{ep, session::Session, value::Tensor};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const FACE_HASH: &str = "34CD7E60AEFF28744C657DE7A3DC64E872D506741DE66987F3426F2B79F88017";
pub const LANDMARK_HASH: &str = "8BBB907FAEBA5F2AC14C4ED4F9D64CD061C3EEA3C1EE12B19E1780FCF4451425";
pub const MATTING_HASH: &str = "07C308CF0FC7E6E8B2065A12ED7FC07E1DE8FEBB7DC7839D7B7F15DD66584DF9";
pub const PARSING_HASH: &str = "506B4C6E514A348980A49FD3F19D53CE3807DAC57FEDAC127E917165FAC0E928";

#[derive(Debug, Clone)]
pub struct PortraitMatte {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct FaceParseMap {
    pub width: u32,
    pub height: u32,
    pub classes: Vec<u8>,
    /// Normalized [x, y, w, h] crop region in source image coordinates.
    pub crop: [f32; 4],
}

pub struct Detector {
    dir: PathBuf,
    env: ort::environment::Environment,
    session: Session,
    landmark: Option<Session>,
    matting: Option<Session>,
    parsing: Option<Session>,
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
fn has_model(dir: &Path, name: &str, hash: &str) -> bool {
    dir.join(name).is_file()
        || MODEL_CACHE
            .get()
            .is_some_and(|p| p.join(hash.to_ascii_lowercase()).is_file())
}
fn build_session(
    env: &ort::environment::Environment,
    gpu: bool,
    profile_path: Option<PathBuf>,
    bytes: &[u8],
) -> Result<Session> {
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
    if let Some(p) = profile_path {
        b = b.with_profiling(p)?;
    }
    Ok(b.commit_from_memory(bytes)?)
}

impl Detector {
    pub fn new(dir: &Path, gpu: bool, profile: bool) -> Result<Self> {
        static READY: OnceLock<std::result::Result<ort::environment::Environment, String>> =
            OnceLock::new();
        let model = weight(dir, "face.onnx", FACE_HASH)?;
        let env = READY
            .get_or_init(|| init(dir).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(String::clone)?
            .clone();
        let session = build_session(
            &env,
            gpu,
            profile.then(|| dir.join(if gpu { "gpu" } else { "cpu" })),
            &model,
        )?;
        let landmark = if has_model(dir, "landmark.onnx", LANDMARK_HASH) {
            let bytes = weight(dir, "landmark.onnx", LANDMARK_HASH)?;
            Some(build_session(
                &env,
                gpu,
                profile.then(|| dir.join(if gpu { "points_gpu" } else { "points_cpu" })),
                &bytes,
            )?)
        } else {
            None
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            env,
            session,
            landmark,
            matting: None,
            parsing: None,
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

    /// Run MODNet photographic portrait matting (512x512 alpha matte in 0..255).
    /// Lazily initializes the DirectML/CPU session on first call.
    pub fn matte(&mut self, data: &[u8], w: u32, h: u32) -> Result<PortraitMatte> {
        if !(1..=2048).contains(&w)
            || !(1..=2048).contains(&h)
            || data.len() != w as usize * h as usize * 4
        {
            return Err("Invalid frame".into());
        }
        if self.matting.is_none() {
            let bytes = weight(&self.dir, "matting.onnx", MATTING_HASH)?;
            self.matting = Some(build_session(&self.env, self.gpu, None, &bytes)?);
        }
        let session = self.matting.as_mut().unwrap();
        let im = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, data).ok_or("frame")?;
        let r512 = image::imageops::resize(&im, 512, 512, image::imageops::FilterType::Triangle);
        let mut input = vec![0f32; 3 * 512 * 512];
        for (i, p) in r512.pixels().enumerate() {
            for c in 0..3 {
                input[c * 512 * 512 + i] = (p[c] as f32 / 127.5) - 1.0;
            }
        }
        let out = session.run(ort::inputs![Tensor::from_array(([1, 3, 512, 512], input))?])?;
        let (_, vals) = out[0].try_extract_tensor::<f32>()?;
        if vals.len() != 512 * 512 {
            return Err("Invalid matting output".into());
        }
        let alpha = vals
            .iter()
            .map(|&v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        Ok(PortraitMatte {
            width: 512,
            height: 512,
            alpha,
        })
    }

    /// Run BiSeNet 19-class semantic face parsing aligned to the primary face region.
    /// Classes: 0=bg, 1=skin, 2=l_brow, 3=r_brow, 4=l_eye, 5=r_eye, 6=glasses,
    /// 7=l_ear, 8=r_ear, 9=ear_r, 10=nose, 11=mouth/teeth, 12=u_lip, 13=l_lip,
    /// 14=neck, 15=neck_l, 16=cloth, 17=hair, 18=hat.
    pub fn parse_face(
        &mut self,
        data: &[u8],
        w: u32,
        h: u32,
        face: Option<&FaceRegion>,
    ) -> Result<FaceParseMap> {
        if !(1..=2048).contains(&w)
            || !(1..=2048).contains(&h)
            || data.len() != w as usize * h as usize * 4
        {
            return Err("Invalid frame".into());
        }
        if self.parsing.is_none() {
            let bytes = weight(&self.dir, "parsing.onnx", PARSING_HASH)?;
            self.parsing = Some(build_session(&self.env, self.gpu, None, &bytes)?);
        }
        let session = self.parsing.as_mut().unwrap();

        let (x0, y0, cw, ch) = if let Some(f) = face {
            let fw = f.w * w as f32;
            let fh = f.h * h as f32;
            let cx = (f.x + f.w * 0.5) * w as f32;
            let cy = (f.y + f.h * 0.55) * h as f32;
            let side = fw.max(fh) * 2.25;
            let sx0 = (cx - side * 0.5).clamp(0.0, (w - 1) as f32).floor() as u32;
            let sy0 = (cy - side * 0.5).clamp(0.0, (h - 1) as f32).floor() as u32;
            let scw = (side.round() as u32).max(16).min(w - sx0);
            let sch = (side.round() as u32).max(16).min(h - sy0);
            (sx0, sy0, scw, sch)
        } else {
            (0, 0, w, h)
        };

        let mut crop_buf = Vec::with_capacity(cw as usize * ch as usize * 4);
        for row in y0..y0 + ch {
            let start = (row as usize * w as usize + x0 as usize) * 4;
            crop_buf.extend_from_slice(&data[start..start + cw as usize * 4]);
        }
        let cropped = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(cw, ch, crop_buf)
            .ok_or("crop frame")?;
        let r512 = image::imageops::resize(&cropped, 512, 512, image::imageops::FilterType::Triangle);
        let mean = [0.485f32, 0.456, 0.406];
        let std = [0.229f32, 0.224, 0.225];
        let hw = 512 * 512;
        let mut input = vec![0f32; 3 * hw];
        for (i, p) in r512.pixels().enumerate() {
            for c in 0..3 {
                input[c * hw + i] = (p[c] as f32 / 255.0 - mean[c]) / std[c];
            }
        }
        let out = session.run(ort::inputs![Tensor::from_array(([1, 3, 512, 512], input))?])?;
        let (_, logits) = out[0].try_extract_tensor::<f32>()?;
        if logits.len() != 19 * hw {
            return Err("Invalid parsing output".into());
        }
        let mut classes = vec![0u8; hw];
        for i in 0..hw {
            let mut best_c = 0u8;
            let mut best_v = f32::NEG_INFINITY;
            for c in 0..19usize {
                let v = logits[c * hw + i];
                if v > best_v {
                    best_v = v;
                    best_c = c as u8;
                }
            }
            classes[i] = best_c;
        }
        Ok(FaceParseMap {
            width: 512,
            height: 512,
            classes,
            crop: [
                x0 as f32 / w as f32,
                y0 as f32 / h as f32,
                cw as f32 / w as f32,
                ch as f32 / h as f32,
            ],
        })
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
