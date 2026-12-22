// High-level AI feature coordinator connecting hardware workload planning,
// singleflight model lifecycle, bounded fallback chains, cancellation and cleanup.

use crate::{
    ai_runtime::{
        CancelToken, InputShape, LoadStage, ModelBackend, ModelRuntime, RuntimeError, RuntimeStats,
        SessionKey, SessionLease, VerifiedDiskModel,
    },
    hardware::{ExecutionBackend, Precision, WorkloadKind, WorkloadProfile},
};
use std::{
    collections::HashMap,
    sync::Mutex,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiFeature {
    FaceDetect,
    SkinRetouch,
    Makeup,
    BackgroundMatting,
    ClothingRetouch,
}

impl AiFeature {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FaceDetect => "face_detect",
            Self::SkinRetouch => "skin_retouch",
            Self::Makeup => "makeup",
            Self::BackgroundMatting => "background_matting",
            Self::ClothingRetouch => "clothing_retouch",
        }
    }

    pub const fn workload(self) -> WorkloadKind {
        match self {
            Self::FaceDetect => WorkloadKind::InteractivePreview,
            Self::SkinRetouch | Self::Makeup | Self::ClothingRetouch => {
                WorkloadKind::PortraitRetouch
            }
            Self::BackgroundMatting => WorkloadKind::BackgroundSegmentation,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSpec {
    pub feature: AiFeature,
    pub model_id: String,
    pub model_version: String,
    pub sha256: String,
    pub max_bytes: usize,
    pub input_shape: InputShape,
}

/// Build an ordered bounded fallback chain from the selected hardware `WorkloadProfile`
/// (e.g. DirectML FP16 full -> tiled 1024 -> tiled 512 -> CPU FP32 tiled 512).
pub fn build_fallback_chain(
    spec: &ModelSpec,
    profile: &WorkloadProfile,
    runtime_version: &str,
    driver_version: &str,
) -> Vec<SessionKey> {
    let mut chain = Vec::new();
    let make_key = |backend: ExecutionBackend, precision: Precision, side_cap: Option<u32>| {
        let shape = match side_cap {
            Some(cap) => InputShape {
                width: spec.input_shape.width.min(cap),
                height: spec.input_shape.height.min(cap),
                channels: spec.input_shape.channels,
            },
            None => spec.input_shape.clone(),
        };
        SessionKey {
            model_id: spec.model_id.clone(),
            model_version: spec.model_version.clone(),
            runtime_version: runtime_version.to_owned(),
            driver_version: if backend == ExecutionBackend::DirectMl {
                driver_version.to_owned()
            } else {
                "cpu".to_owned()
            },
            adapter_luid: if backend == ExecutionBackend::DirectMl {
                profile.adapter_luid.clone()
            } else {
                None
            },
            backend,
            precision,
            input_shape: shape,
        }
    };

    if profile.backend == ExecutionBackend::DirectMl {
        let primary = make_key(ExecutionBackend::DirectMl, profile.precision, profile.tile_size);
        chain.push(primary);
        // Add lower-memory tiled DirectML step before dropping to CPU.
        if profile.tile_size.is_none() || profile.tile_size.is_some_and(|t| t > 512) {
            let tiled = make_key(ExecutionBackend::DirectMl, Precision::Fp16, Some(512));
            if chain.last() != Some(&tiled) {
                chain.push(tiled);
            }
        }
    }

    let cpu_fallback = make_key(ExecutionBackend::Cpu, Precision::Fp32, Some(512));
    if chain.last() != Some(&cpu_fallback) {
        chain.push(cpu_fallback);
    }
    chain
}

pub struct AiCoordinator<S> {
    runtime: ModelRuntime<S>,
    active_requests: Mutex<HashMap<String, CancelToken>>,
    registered_models: Mutex<Vec<ModelSpec>>,
}

impl<S: Send + Sync + 'static> AiCoordinator<S> {
    pub fn new(budget_bytes: u64) -> Self {
        Self {
            runtime: ModelRuntime::new(budget_bytes),
            active_requests: Mutex::new(HashMap::new()),
            registered_models: Mutex::new(Vec::new()),
        }
    }

    pub fn register_model(&self, spec: ModelSpec, verified_disk: Option<VerifiedDiskModel>) {
        if let Some(disk) = verified_disk {
            self.runtime.register_verified_disk_model(disk);
        }
        let mut models = self.registered_models.lock().unwrap();
        if let Some(existing) = models.iter_mut().find(|m| m.model_id == spec.model_id) {
            *existing = spec;
        } else {
            models.push(spec);
        }
    }

    /// Returns relative `models/` paths that must be retained during post-update cache cleanup.
    pub fn active_model_keep_paths(&self) -> Vec<String> {
        self.registered_models
            .lock()
            .unwrap()
            .iter()
            .map(|m| format!("{}/{}", m.model_id, m.sha256))
            .collect()
    }

    pub fn acquire_for_feature<B: ModelBackend<S>>(
        &self,
        request_id: &str,
        spec: &ModelSpec,
        profile: &WorkloadProfile,
        runtime_version: &str,
        driver_version: &str,
        backend: &B,
        on_stage: impl FnMut(LoadStage),
    ) -> Result<SessionLease<S>, RuntimeError> {
        let token = CancelToken::new();
        self.active_requests
            .lock()
            .unwrap()
            .insert(request_id.to_owned(), token.clone());
        let candidates = build_fallback_chain(spec, profile, runtime_version, driver_version);
        let max_attempts = candidates.len().saturating_mul(2).max(2);
        let result = self
            .runtime
            .acquire_with_fallback(&candidates, backend, &token, max_attempts, on_stage);
        self.active_requests.lock().unwrap().remove(request_id);
        result
    }

    pub fn cancel_request(&self, request_id: &str) -> bool {
        if let Some(token) = self.active_requests.lock().unwrap().get(request_id) {
            token.cancel();
            true
        } else {
            false
        }
    }

    pub fn set_budget(&self, budget_bytes: u64) {
        self.runtime.set_budget(budget_bytes);
    }

    pub fn invalidate_adapter(&self, adapter_luid: Option<&str>) {
        self.runtime.invalidate_adapter(adapter_luid);
    }

    pub fn stats(&self) -> RuntimeStats {
        self.runtime.stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::{GpuKind, SelectionReason};

    fn sample_spec() -> ModelSpec {
        ModelSpec {
            feature: AiFeature::SkinRetouch,
            model_id: "skin-retouch".into(),
            model_version: "2.0.0".into(),
            sha256: "a".repeat(64),
            max_bytes: 64 * 1024 * 1024,
            input_shape: InputShape {
                width: 1024,
                height: 1024,
                channels: 3,
            },
        }
    }

    #[test]
    fn builds_gpu_to_tiled_to_cpu_fallback_chain_and_tracks_keep_paths() {
        let spec = sample_spec();
        let dgpu_profile = WorkloadProfile {
            workload: WorkloadKind::PortraitRetouch,
            backend: ExecutionBackend::DirectMl,
            precision: Precision::Fp16,
            adapter_name: Some("RTX 4060".into()),
            adapter_luid: Some("00000000:00010001".into()),
            adapter_kind: Some(GpuKind::Discrete),
            memory_budget_bytes: 4 * 1024 * 1024 * 1024,
            max_concurrency: 2,
            tile_size: None,
            preview_max_dim: 1500,
            allow_prefetch: true,
            cpu_threads: 6,
            reason: SelectionReason::DiscreteGpu,
        };
        let chain = build_fallback_chain(&spec, &dgpu_profile, "ort-1.20", "566.14");
        assert_eq!(chain.len(), 3);
        assert_eq!(chain[0].backend, ExecutionBackend::DirectMl);
        assert_eq!(chain[0].input_shape.width, 1024);
        assert_eq!(chain[1].backend, ExecutionBackend::DirectMl);
        assert_eq!(chain[1].input_shape.width, 512);
        assert_eq!(chain[2].backend, ExecutionBackend::Cpu);
        assert_eq!(chain[2].precision, Precision::Fp32);

        let coord = AiCoordinator::<String>::new(512 * 1024 * 1024);
        coord.register_model(spec.clone(), None);
        assert_eq!(
            coord.active_model_keep_paths(),
            vec![format!("skin-retouch/{}", "a".repeat(64))]
        );
    }
}
