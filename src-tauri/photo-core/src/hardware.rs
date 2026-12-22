// Hardware capability classification and per-workload profile selection.
// Pure Rust so planning logic is unit-tested on every platform and reused by Windows DXGI probing.

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuKind {
    Discrete,
    Integrated,
    Unknown,
}

impl GpuKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Discrete => "discrete",
            Self::Integrated => "integrated",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryInfo {
    pub available: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemorySegmentBudget {
    pub budget: u64,
    pub usage: u64,
    pub remaining: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuAdapter {
    pub name: String,
    pub vendor_id: Option<u32>,
    pub device_id: Option<u32>,
    pub luid: Option<String>,
    pub dedicated: u64,
    pub shared: u64,
    pub local: Option<MemorySegmentBudget>,
    pub non_local: Option<MemorySegmentBudget>,
    pub high_performance_rank: Option<usize>,
}

impl GpuAdapter {
    pub fn kind(&self) -> GpuKind {
        let lower = self.name.to_ascii_lowercase();
        let integrated_hint = lower.contains("uhd graphics")
            || lower.contains("hd graphics")
            || lower.contains("iris")
            || lower.contains("integrated")
            || lower.contains("radeon(tm) graphics")
            || lower.contains("vega")
            || lower.contains("apple")
            || lower.contains("adreno");
        if self.dedicated >= 2 * GIB && !integrated_hint {
            return GpuKind::Discrete;
        }
        if self.dedicated >= GIB && !integrated_hint && self.shared < self.dedicated.saturating_mul(6)
        {
            return GpuKind::Discrete;
        }
        if self.dedicated > 0 || self.shared > 0 {
            return GpuKind::Integrated;
        }
        GpuKind::Unknown
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareSnapshot {
    pub threads: Option<usize>,
    pub memory: Option<MemoryInfo>,
    pub adapters: Vec<GpuAdapter>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadKind {
    InteractivePreview,
    PortraitRetouch,
    BackgroundSegmentation,
    BatchExport,
}

impl WorkloadKind {
    pub const ALL: [Self; 4] = [
        Self::InteractivePreview,
        Self::PortraitRetouch,
        Self::BackgroundSegmentation,
        Self::BatchExport,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InteractivePreview => "interactive_preview",
            Self::PortraitRetouch => "portrait_retouch",
            Self::BackgroundSegmentation => "background_segmentation",
            Self::BatchExport => "batch_export",
        }
    }

    const fn min_gpu_budget(self) -> u64 {
        match self {
            Self::InteractivePreview => 256 * MIB,
            Self::PortraitRetouch => 512 * MIB,
            Self::BackgroundSegmentation => 768 * MIB,
            Self::BatchExport => 512 * MIB,
        }
    }

    const fn full_frame_budget(self) -> u64 {
        match self {
            Self::InteractivePreview => 1536 * MIB,
            Self::PortraitRetouch => 3 * GIB,
            Self::BackgroundSegmentation => 4 * GIB,
            Self::BatchExport => 3 * GIB,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExecutionBackend {
    DirectMl,
    Cpu,
}

impl ExecutionBackend {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DirectMl => "directml",
            Self::Cpu => "cpu",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Precision {
    Fp16,
    Fp32,
}

impl Precision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fp16 => "fp16",
            Self::Fp32 => "fp32",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionReason {
    DiscreteGpu,
    IntegratedGpu,
    LowVramFallback,
    NoHardwareGpu,
}

impl SelectionReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DiscreteGpu => "discrete_gpu",
            Self::IntegratedGpu => "integrated_gpu",
            Self::LowVramFallback => "low_vram_fallback",
            Self::NoHardwareGpu => "no_hardware_gpu",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkloadProfile {
    pub workload: WorkloadKind,
    pub backend: ExecutionBackend,
    pub precision: Precision,
    pub adapter_name: Option<String>,
    pub adapter_luid: Option<String>,
    pub adapter_kind: Option<GpuKind>,
    pub memory_budget_bytes: u64,
    pub max_concurrency: usize,
    pub tile_size: Option<u32>,
    pub preview_max_dim: u32,
    pub allow_prefetch: bool,
    pub cpu_threads: usize,
    pub reason: SelectionReason,
}

/// Compute safe usable system RAM after reserving headroom for Windows, display and editor UI.
pub fn usable_system_ram(memory: Option<MemoryInfo>) -> u64 {
    let Some(mem) = memory else {
        return 1024 * MIB;
    };
    let reserve = (mem.total / 5).clamp(2 * GIB, 4 * GIB);
    if mem.available > reserve {
        mem.available - reserve
    } else {
        // Under tight RAM pressure, never starve the OS; cap working budget tightly.
        (mem.available / 2).min(512 * MIB)
    }
}

/// Estimate safe GPU working budget for an adapter without double-counting dedicated + shared RAM.
pub fn safe_adapter_budget(adapter: &GpuAdapter, usable_ram: u64) -> u64 {
    let kind = adapter.kind();
    match kind {
        GpuKind::Discrete => {
            let raw = match adapter.local {
                Some(seg) if seg.budget > 0 => seg.remaining,
                _ => adapter.dedicated.saturating_mul(70) / 100,
            };
            let headroom = (raw.saturating_mul(15) / 100).clamp(256 * MIB, GIB);
            raw.saturating_sub(headroom)
        }
        GpuKind::Integrated | GpuKind::Unknown => {
            // Integrated GPUs share system RAM. Bound by the tightest of DXGI budget, shared cap and usable RAM.
            let dxgi_remaining = match (adapter.local, adapter.non_local) {
                (Some(local), _) if local.budget > 0 => Some(local.remaining),
                (_, Some(non_local)) if non_local.budget > 0 => Some(non_local.remaining),
                _ => None,
            };
            let shared_cap = if adapter.shared > 0 {
                adapter.shared.saturating_mul(70) / 100
            } else {
                usable_ram
            };
            let base = dxgi_remaining
                .map(|rem| rem.min(shared_cap))
                .unwrap_or(shared_cap)
                .min(usable_ram);
            let headroom = (base.saturating_mul(15) / 100).clamp(128 * MIB, 512 * MIB);
            base.saturating_sub(headroom)
        }
    }
}

fn cpu_worker_threads(threads: usize, workload: WorkloadKind, under_ram_pressure: bool) -> usize {
    if threads <= 2 {
        return 1;
    }
    let reserved_for_ui = if threads >= 8 { 2 } else { 1 };
    let pool = threads.saturating_sub(reserved_for_ui).max(1);
    match workload {
        WorkloadKind::InteractivePreview => pool.min(4),
        WorkloadKind::BatchExport => {
            if under_ram_pressure {
                1
            } else {
                pool.min(4)
            }
        }
        WorkloadKind::PortraitRetouch | WorkloadKind::BackgroundSegmentation => {
            if under_ram_pressure {
                (pool / 2).max(1).min(4)
            } else {
                pool.min(8)
            }
        }
    }
}

/// Select the fastest stable hardware configuration for each PK-Foto workload.
pub fn plan_workloads(snapshot: &HardwareSnapshot) -> Vec<WorkloadProfile> {
    let threads = snapshot.threads.unwrap_or(4).max(1);
    let usable_ram = usable_system_ram(snapshot.memory);
    let ram_pressure = usable_ram < 1536 * MIB;
    let preview_max_dim = if ram_pressure { 1024 } else { 1500 };

    WorkloadKind::ALL
        .into_iter()
        .map(|workload| {
            let min_gpu = workload.min_gpu_budget();
            let best_gpu = snapshot
                .adapters
                .iter()
                .enumerate()
                .map(|(idx, adapter)| {
                    let kind = adapter.kind();
                    let budget = safe_adapter_budget(adapter, usable_ram);
                    (idx, adapter, kind, budget)
                })
                .filter(|(_, _, _, budget)| *budget >= min_gpu)
                .max_by(|(idx_a, a, kind_a, bud_a), (idx_b, b, kind_b, bud_b)| {
                    // Prefer discrete adapters that satisfy the budget, then higher safe budget,
                    // then DXGI high-performance rank, then earlier enumeration index.
                    let tier = |k: GpuKind| match k {
                        GpuKind::Discrete => 2u8,
                        GpuKind::Integrated => 1u8,
                        GpuKind::Unknown => 0u8,
                    };
                    tier(*kind_a)
                        .cmp(&tier(*kind_b))
                        .then_with(|| bud_a.cmp(bud_b))
                        .then_with(|| {
                            let ra = a.high_performance_rank.unwrap_or(usize::MAX);
                            let rb = b.high_performance_rank.unwrap_or(usize::MAX);
                            rb.cmp(&ra)
                        })
                        .then_with(|| idx_b.cmp(idx_a))
                });

            let cpu_threads = cpu_worker_threads(threads, workload, ram_pressure);

            if let Some((_, adapter, kind, budget)) = best_gpu {
                let tile_size = if budget >= workload.full_frame_budget() {
                    None
                } else if budget >= 1536 * MIB {
                    Some(1024)
                } else {
                    Some(512)
                };
                let max_concurrency = match workload {
                    WorkloadKind::InteractivePreview => 1,
                    WorkloadKind::BatchExport => {
                        if ram_pressure || threads < 4 || budget < 1536 * MIB {
                            1
                        } else if budget >= 4 * GIB && usable_ram >= 4 * GIB && threads >= 8 {
                            3
                        } else {
                            2
                        }
                    }
                    WorkloadKind::PortraitRetouch | WorkloadKind::BackgroundSegmentation => {
                        if kind == GpuKind::Discrete
                            && budget >= 4 * GIB
                            && usable_ram >= 3 * GIB
                            && threads >= 6
                        {
                            2
                        } else {
                            1
                        }
                    }
                };
                let allow_prefetch = !ram_pressure && budget >= 2 * GIB && usable_ram >= 2 * GIB;
                WorkloadProfile {
                    workload,
                    backend: ExecutionBackend::DirectMl,
                    precision: Precision::Fp16,
                    adapter_name: Some(adapter.name.clone()),
                    adapter_luid: adapter.luid.clone(),
                    adapter_kind: Some(kind),
                    memory_budget_bytes: budget,
                    max_concurrency,
                    tile_size,
                    preview_max_dim,
                    allow_prefetch,
                    cpu_threads,
                    reason: if kind == GpuKind::Discrete {
                        SelectionReason::DiscreteGpu
                    } else {
                        SelectionReason::IntegratedGpu
                    },
                }
            } else {
                let reason = if snapshot.adapters.is_empty() {
                    SelectionReason::NoHardwareGpu
                } else {
                    SelectionReason::LowVramFallback
                };
                let cpu_budget = usable_ram.min(4 * GIB);
                let max_concurrency = match workload {
                    WorkloadKind::InteractivePreview => 1,
                    WorkloadKind::BatchExport => {
                        if ram_pressure || threads < 4 {
                            1
                        } else {
                            (threads / 4).clamp(1, 2)
                        }
                    }
                    WorkloadKind::PortraitRetouch | WorkloadKind::BackgroundSegmentation => 1,
                };
                WorkloadProfile {
                    workload,
                    backend: ExecutionBackend::Cpu,
                    precision: Precision::Fp32,
                    adapter_name: None,
                    adapter_luid: None,
                    adapter_kind: None,
                    memory_budget_bytes: cpu_budget,
                    max_concurrency,
                    tile_size: Some(512),
                    preview_max_dim,
                    allow_prefetch: false,
                    cpu_threads,
                    reason,
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(budget_gib: u64, usage_mib: u64) -> MemorySegmentBudget {
        let budget = budget_gib * GIB;
        let usage = usage_mib * MIB;
        MemorySegmentBudget {
            budget,
            usage,
            remaining: budget.saturating_sub(usage),
        }
    }

    #[test]
    fn hybrid_laptop_prefers_discrete_gpu_and_falls_back_when_vram_exhausted() {
        let igpu = GpuAdapter {
            name: "Intel(R) Iris(R) Xe Graphics".into(),
            vendor_id: Some(0x8086),
            device_id: Some(0x46A6),
            luid: Some("00000000:00010001".into()),
            dedicated: 128 * MIB,
            shared: 8 * GIB,
            local: Some(seg(6, 512)),
            non_local: None,
            high_performance_rank: Some(1),
        };
        let dgpu = GpuAdapter {
            name: "NVIDIA GeForce RTX 4060 Laptop GPU".into(),
            vendor_id: Some(0x10DE),
            device_id: Some(0x28E0),
            luid: Some("00000000:00020002".into()),
            dedicated: 8 * GIB,
            shared: 8 * GIB,
            local: Some(seg(7, 512)),
            non_local: Some(seg(8, 0)),
            high_performance_rank: Some(0),
        };
        assert_eq!(igpu.kind(), GpuKind::Integrated);
        assert_eq!(dgpu.kind(), GpuKind::Discrete);

        let snap = HardwareSnapshot {
            threads: Some(16),
            memory: Some(MemoryInfo {
                available: 12 * GIB,
                total: 16 * GIB,
            }),
            adapters: vec![igpu.clone(), dgpu.clone()],
        };
        let profiles = plan_workloads(&snap);
        let retouch = profiles
            .iter()
            .find(|p| p.workload == WorkloadKind::PortraitRetouch)
            .unwrap();
        assert_eq!(retouch.backend, ExecutionBackend::DirectMl);
        assert_eq!(retouch.reason, SelectionReason::DiscreteGpu);
        assert_eq!(retouch.adapter_luid.as_deref(), Some("00000000:00020002"));
        assert_eq!(retouch.tile_size, None);
        assert!(retouch.allow_prefetch);
        assert_eq!(retouch.max_concurrency, 2);

        // Now simulate another app consuming nearly all dGPU VRAM.
        let mut busy_dgpu = dgpu;
        busy_dgpu.local = Some(MemorySegmentBudget {
            budget: 7 * GIB,
            usage: 7 * GIB - 200 * MIB,
            remaining: 200 * MIB,
        });
        let pressured = HardwareSnapshot {
            adapters: vec![igpu, busy_dgpu],
            ..snap
        };
        let profiles = plan_workloads(&pressured);
        let retouch = profiles
            .iter()
            .find(|p| p.workload == WorkloadKind::PortraitRetouch)
            .unwrap();
        assert_eq!(retouch.backend, ExecutionBackend::DirectMl);
        assert_eq!(retouch.reason, SelectionReason::IntegratedGpu);
        assert_eq!(retouch.adapter_luid.as_deref(), Some("00000000:00010001"));
    }

    #[test]
    fn integrated_gpu_never_double_counts_shared_ram_and_respects_ram_pressure() {
        let igpu = GpuAdapter {
            name: "Intel(R) UHD Graphics".into(),
            vendor_id: Some(0x8086),
            device_id: Some(0x9A49),
            luid: Some("00000000:0000abcd".into()),
            dedicated: 128 * MIB,
            shared: 4 * GIB,
            local: Some(seg(4, 256)),
            non_local: None,
            high_performance_rank: Some(0),
        };
        let tight = HardwareSnapshot {
            threads: Some(4),
            memory: Some(MemoryInfo {
                available: 1500 * MIB,
                total: 8 * GIB,
            }),
            adapters: vec![igpu],
        };
        let profiles = plan_workloads(&tight);
        let seg_profile = profiles
            .iter()
            .find(|p| p.workload == WorkloadKind::BackgroundSegmentation)
            .unwrap();
        // Available RAM is below reserve, so usable RAM is capped at 512 MiB -> below 768 MiB GPU minimum.
        assert_eq!(seg_profile.backend, ExecutionBackend::Cpu);
        assert_eq!(seg_profile.reason, SelectionReason::LowVramFallback);
        assert!(!seg_profile.allow_prefetch);
        assert_eq!(seg_profile.preview_max_dim, 1024);
        assert_eq!(seg_profile.tile_size, Some(512));
    }

    #[test]
    fn no_adapter_selects_bounded_cpu_fallback() {
        let snap = HardwareSnapshot {
            threads: Some(8),
            memory: Some(MemoryInfo {
                available: 10 * GIB,
                total: 16 * GIB,
            }),
            adapters: vec![],
        };
        let profiles = plan_workloads(&snap);
        assert_eq!(profiles.len(), 4);
        for profile in &profiles {
            assert_eq!(profile.backend, ExecutionBackend::Cpu);
            assert_eq!(profile.precision, Precision::Fp32);
            assert_eq!(profile.reason, SelectionReason::NoHardwareGpu);
            assert!(!profile.allow_prefetch);
            assert!(profile.cpu_threads >= 1 && profile.cpu_threads < 8);
        }
    }
}
