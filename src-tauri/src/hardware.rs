// On-demand Windows diagnostics and per-workload profile selection.
// Never initialize the GPU on the UI thread.
use pk_photo_core::hardware::{
    GpuAdapter, HardwareSnapshot, MemoryInfo, MemorySegmentBudget, plan_workloads,
};
use serde_json::{Value, json};

#[cfg(windows)]
fn collect_snapshot() -> HardwareSnapshot {
    use std::collections::HashMap;
    use windows::{
        Win32::{
            Graphics::Dxgi::*,
            System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        },
        core::Interface,
    };

    let mut ram = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: The length is initialized and storage lives throughout the call.
    let memory = unsafe { GlobalMemoryStatusEx(&mut ram) }
        .ok()
        .map(|()| MemoryInfo {
            available: ram.ullAvailPhys,
            total: ram.ullTotalPhys,
        });

    let mut adapters = Vec::new();
    // SAFETY: All DXGI interfaces stay on this worker. Out parameters point to
    // initialized storage and are consumed only after a successful query.
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut hp_rank: HashMap<(i32, u32), usize> = HashMap::new();
            if let Ok(factory6) = factory.cast::<IDXGIFactory6>() {
                for rank in 0u32.. {
                    let Ok(adapter) = factory6.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                        rank,
                        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                    ) else {
                        break;
                    };
                    if let Ok(desc) = adapter.GetDesc1() {
                        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 {
                            hp_rank
                                .entry((desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart))
                                .or_insert(rank as usize);
                        }
                    }
                }
            }

            let query_segment = |v3: &IDXGIAdapter3, group| {
                let mut data = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                v3.QueryVideoMemoryInfo(0, group, &mut data)
                    .ok()
                    .map(|()| MemorySegmentBudget {
                        budget: data.Budget,
                        usage: data.CurrentUsage,
                        remaining: data.Budget.saturating_sub(data.CurrentUsage),
                    })
            };

            for index in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(index) else {
                    break;
                };
                let Ok(desc) = adapter.GetDesc1() else {
                    continue;
                };
                if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let end = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.Description.len());
                let v3 = adapter.cast::<IDXGIAdapter3>().ok();
                let local = v3
                    .as_ref()
                    .and_then(|a| query_segment(a, DXGI_MEMORY_SEGMENT_GROUP_LOCAL));
                let non_local = v3
                    .as_ref()
                    .and_then(|a| query_segment(a, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL));
                let luid_key = (desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart);
                let luid = format!("{:08x}:{:08x}", luid_key.0 as u32, luid_key.1);

                adapters.push(GpuAdapter {
                    name: String::from_utf16_lossy(&desc.Description[..end]),
                    vendor_id: Some(desc.VendorId),
                    device_id: Some(desc.DeviceId),
                    luid: Some(luid),
                    dedicated: desc.DedicatedVideoMemory as u64,
                    shared: desc.SharedSystemMemory as u64,
                    local,
                    non_local,
                    high_performance_rank: hp_rank.get(&luid_key).copied(),
                });
            }
        }
    }

    HardwareSnapshot {
        threads: std::thread::available_parallelism().ok().map(|n| n.get()),
        memory,
        adapters,
    }
}

#[cfg(not(windows))]
fn collect_snapshot() -> HardwareSnapshot {
    HardwareSnapshot {
        threads: std::thread::available_parallelism().ok().map(|n| n.get()),
        memory: None,
        adapters: Vec::new(),
    }
}

fn segment_json(segment: Option<MemorySegmentBudget>) -> Value {
    match segment {
        Some(seg) => json!({
            "budget": seg.budget,
            "usage": seg.usage,
            "remaining": seg.remaining,
        }),
        None => Value::Null,
    }
}

fn snapshot() -> Value {
    let info = collect_snapshot();
    let profiles = plan_workloads(&info);
    let memory = info.memory.map(|m| {
        json!({
            "available": m.available,
            "total": m.total,
        })
    });
    let adapters: Vec<Value> = info
        .adapters
        .iter()
        .map(|a| {
            json!({
                "name": a.name,
                "kind": a.kind().as_str(),
                "vendor_id": a.vendor_id,
                "device_id": a.device_id,
                "luid": a.luid,
                "dedicated": a.dedicated,
                "shared": a.shared,
                "local": segment_json(a.local),
                "non_local": segment_json(a.non_local),
                "high_performance_rank": a.high_performance_rank,
            })
        })
        .collect();
    let profiles_json: Vec<Value> = profiles
        .iter()
        .map(|p| {
            json!({
                "workload": p.workload.as_str(),
                "backend": p.backend.as_str(),
                "precision": p.precision.as_str(),
                "adapter_name": p.adapter_name,
                "adapter_luid": p.adapter_luid,
                "adapter_kind": p.adapter_kind.map(|k| k.as_str()),
                "memory_budget_bytes": p.memory_budget_bytes,
                "max_concurrency": p.max_concurrency,
                "tile_size": p.tile_size,
                "preview_max_dim": p.preview_max_dim,
                "allow_prefetch": p.allow_prefetch,
                "cpu_threads": p.cpu_threads,
                "reason": p.reason.as_str(),
            })
        })
        .collect();
    json!({
        "threads": info.threads,
        "memory": memory,
        "adapters": adapters,
        "profiles": profiles_json,
    })
}

#[tauri::command]
pub async fn hardware_snapshot(state: crate::Shared<'_>) -> Result<Value, String> {
    crate::license::require()?;
    if !state.lock().map_err(crate::err)?.ready {
        return Err("Unavailable".into());
    }
    tauri::async_runtime::spawn_blocking(snapshot)
        .await
        .map_err(crate::err)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn enumerate_without_requiring_a_physical_gpu() {
        let info = super::snapshot();
        assert!(info["threads"].as_u64().is_some_and(|threads| threads > 0));
        let memory = &info["memory"];
        assert!(memory["total"].as_u64().unwrap() > 0);
        assert!(memory["available"].as_u64().unwrap() <= memory["total"].as_u64().unwrap());
        for adapter in info["adapters"].as_array().unwrap() {
            assert!(adapter["name"].is_string());
            let local = &adapter["local"];
            if !local.is_null() {
                let budget = local["budget"].as_u64().unwrap();
                let used = local["usage"].as_u64().unwrap();
                assert_eq!(
                    local["remaining"].as_u64(),
                    Some(budget.saturating_sub(used))
                );
            }
        }
        let profiles = info["profiles"].as_array().unwrap();
        assert_eq!(profiles.len(), 4);
        for profile in profiles {
            assert!(profile["workload"].is_string());
            assert!(profile["backend"].is_string());
            assert!(profile["cpu_threads"].as_u64().unwrap() >= 1);
        }
    }
}
