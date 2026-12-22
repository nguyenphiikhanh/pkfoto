// AI model lifecycle, singleflight load coalescing, memory-bounded session/buffer caching
// and bounded OOM/device-loss fallback recovery per .agent/ai-performance.md.

use crate::hardware::{ExecutionBackend, Precision};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputShape {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionKey {
    pub model_id: String,
    pub model_version: String,
    pub runtime_version: String,
    pub driver_version: String,
    pub adapter_luid: Option<String>,
    pub backend: ExecutionBackend,
    pub precision: Precision,
    pub input_shape: InputShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryFootprint {
    pub weights_bytes: u64,
    pub intermediate_bytes: u64,
    pub workspace_bytes: u64,
    pub io_buffers_bytes: u64,
}

impl MemoryFootprint {
    pub const fn total_bytes(&self) -> u64 {
        self.weights_bytes
            .saturating_add(self.intermediate_bytes)
            .saturating_add(self.workspace_bytes)
            .saturating_add(self.io_buffers_bytes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStage {
    DiskRead,
    Verify,
    CreateSession,
    UploadWeights,
    WarmUp,
    Ready,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadMetrics {
    pub disk_read_us: u64,
    pub verify_us: u64,
    pub session_create_us: u64,
    pub gpu_upload_us: u64,
    pub warm_up_us: u64,
    pub transfer_bytes: u64,
    pub reused_session: bool,
    pub coalesced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedDiskModel {
    pub model_id: String,
    pub model_version: String,
    pub sha256: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    OutOfMemory,
    DeviceLost,
    UnsupportedOp(String),
    Io(String),
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    Cancelled,
    MemoryExhausted,
    DeviceLost,
    BackendUnavailable(String),
}

impl RuntimeError {
    /// Stable localization error code mapped by the frontend in EN and VI.
    pub const fn locale_code(&self) -> &'static str {
        match self {
            Self::Cancelled => "ai_cancelled",
            Self::MemoryExhausted => "ai_oom",
            Self::DeviceLost => "ai_device_lost",
            Self::BackendUnavailable(_) => "ai_unavailable",
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RuntimeStats {
    pub physical_loads: u64,
    pub coalesced_loads: u64,
    pub cache_hits: u64,
    pub weight_uploads: u64,
    pub total_transfer_bytes: u64,
    pub evictions: u64,
    pub reloads: u64,
    pub peak_resident_bytes: u64,
    pub current_resident_bytes: u64,
    pub active_leases: usize,
    pub buffer_pool_hits: u64,
    pub buffer_pool_misses: u64,
}

pub struct LoadedSession<S> {
    pub session: Arc<S>,
    pub footprint: MemoryFootprint,
    pub metrics: LoadMetrics,
}

/// Backend loader trait implemented by real execution providers (e.g. DirectML/CPU ONNX Runtime)
/// and deterministic test doubles.
pub trait ModelBackend<S>: Send + Sync {
    fn load_and_warmup(
        &self,
        key: &SessionKey,
        disk: Option<&VerifiedDiskModel>,
        cancel: &CancelToken,
        on_stage: &mut dyn FnMut(LoadStage),
    ) -> Result<LoadedSession<S>, BackendError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BufferKey {
    pub adapter_luid: Option<String>,
    pub backend: ExecutionBackend,
    pub capacity_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReusableBuffer {
    pub id: u64,
    pub key: BufferKey,
}

struct ResidentEntry<S> {
    session: Arc<S>,
    footprint: MemoryFootprint,
    active_leases: usize,
    last_used_tick: u64,
    invalidated: bool,
}

struct InflightLoad<S> {
    state: Mutex<InflightState<S>>,
    ready: Condvar,
    shared_cancel: CancelToken,
}

struct InflightState<S> {
    waiters: usize,
    result: Option<Result<(Arc<S>, MemoryFootprint, LoadMetrics), BackendError>>,
}

struct RuntimeInner<S> {
    budget_bytes: u64,
    resident_bytes: u64,
    pooled_buffer_bytes: u64,
    tick: u64,
    interactive_active: usize,
    memory_pressure: bool,
    resident: HashMap<SessionKey, ResidentEntry<S>>,
    inflight: HashMap<SessionKey, Arc<InflightLoad<S>>>,
    evicted_before: HashMap<SessionKey, Instant>,
    disk_cache: HashMap<(String, String), VerifiedDiskModel>,
    buffer_pool: HashMap<BufferKey, VecDeque<ReusableBuffer>>,
    next_buffer_id: u64,
    stats: RuntimeStats,
}

impl<S> RuntimeInner<S> {
    fn total_tracked_bytes(&self) -> u64 {
        self.resident_bytes.saturating_add(self.pooled_buffer_bytes)
    }

    fn update_peak(&mut self) {
        let current = self.total_tracked_bytes();
        self.stats.current_resident_bytes = current;
        if current > self.stats.peak_resident_bytes {
            self.stats.peak_resident_bytes = current;
        }
    }

    fn evict_idle_for(&mut self, needed_bytes: u64) -> bool {
        // First drop pooled idle buffers to keep compiled model sessions resident when possible.
        if self.total_tracked_bytes().saturating_add(needed_bytes) > self.budget_bytes {
            let keys: Vec<BufferKey> = self.buffer_pool.keys().cloned().collect();
            for key in keys {
                if self.total_tracked_bytes().saturating_add(needed_bytes) <= self.budget_bytes {
                    break;
                }
                if let Some(queue) = self.buffer_pool.get_mut(&key) {
                    while let Some(buf) = queue.pop_front() {
                        self.pooled_buffer_bytes =
                            self.pooled_buffer_bytes.saturating_sub(buf.key.capacity_bytes);
                        let tracked = self.resident_bytes.saturating_add(self.pooled_buffer_bytes);
                        if tracked.saturating_add(needed_bytes) <= self.budget_bytes {
                            break;
                        }
                    }
                    if queue.is_empty() {
                        self.buffer_pool.remove(&key);
                    }
                }
            }
        }

        // Next evict idle sessions in LRU order. Never evict sessions with active_leases > 0.
        while self.total_tracked_bytes().saturating_add(needed_bytes) > self.budget_bytes {
            let candidate = self
                .resident
                .iter()
                .filter(|(_, entry)| entry.active_leases == 0)
                .min_by_key(|(_, entry)| entry.last_used_tick)
                .map(|(k, _)| k.clone());
            let Some(victim_key) = candidate else {
                break;
            };
            if let Some(victim) = self.resident.remove(&victim_key) {
                self.resident_bytes = self
                    .resident_bytes
                    .saturating_sub(victim.footprint.total_bytes());
                self.stats.evictions += 1;
                self.evicted_before.insert(victim_key, Instant::now());
            }
        }
        self.update_peak();
        self.total_tracked_bytes().saturating_add(needed_bytes) <= self.budget_bytes
    }

    fn evict_all_idle(&mut self) {
        self.buffer_pool.clear();
        self.pooled_buffer_bytes = 0;
        let idle_keys: Vec<SessionKey> = self
            .resident
            .iter()
            .filter(|(_, entry)| entry.active_leases == 0)
            .map(|(k, _)| k.clone())
            .collect();
        for key in idle_keys {
            if let Some(victim) = self.resident.remove(&key) {
                self.resident_bytes = self
                    .resident_bytes
                    .saturating_sub(victim.footprint.total_bytes());
                self.stats.evictions += 1;
                self.evicted_before.insert(key, Instant::now());
            }
        }
        self.update_peak();
    }
}

/// Active lease preventing eviction while a model session is running inference.
pub struct SessionLease<S> {
    runtime: Arc<Mutex<RuntimeInner<S>>>,
    key: SessionKey,
    session: Arc<S>,
    metrics: LoadMetrics,
    tracked: bool,
}

impl<S> SessionLease<S> {
    pub fn session(&self) -> &S {
        &self.session
    }

    pub fn metrics(&self) -> LoadMetrics {
        self.metrics
    }

    pub fn key(&self) -> &SessionKey {
        &self.key
    }
}

impl<S> Drop for SessionLease<S> {
    fn drop(&mut self) {
        if !self.tracked {
            return;
        }
        if let Ok(mut inner) = self.runtime.lock() {
            inner.stats.active_leases = inner.stats.active_leases.saturating_sub(1);
            let mut remove_invalid = false;
            inner.tick += 1;
            let tick = inner.tick;
            if let Some(entry) = inner.resident.get_mut(&self.key) {
                entry.active_leases = entry.active_leases.saturating_sub(1);
                entry.last_used_tick = tick;
                if entry.invalidated && entry.active_leases == 0 {
                    remove_invalid = true;
                }
            }
            if remove_invalid {
                if let Some(entry) = inner.resident.remove(&self.key) {
                    inner.resident_bytes = inner
                        .resident_bytes
                        .saturating_sub(entry.footprint.total_bytes());
                    inner.stats.evictions += 1;
                }
            }
            inner.update_peak();
        }
    }
}

pub struct ModelRuntime<S> {
    inner: Arc<Mutex<RuntimeInner<S>>>,
    thrash_cooldown: Duration,
    generation: AtomicU64,
}

impl<S: Send + Sync + 'static> ModelRuntime<S> {
    pub fn new(budget_bytes: u64) -> Self {
        Self::with_thrash_cooldown(budget_bytes, Duration::from_secs(5))
    }

    pub fn with_thrash_cooldown(budget_bytes: u64, thrash_cooldown: Duration) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RuntimeInner {
                budget_bytes,
                resident_bytes: 0,
                pooled_buffer_bytes: 0,
                tick: 0,
                interactive_active: 0,
                memory_pressure: false,
                resident: HashMap::new(),
                inflight: HashMap::new(),
                evicted_before: HashMap::new(),
                disk_cache: HashMap::new(),
                buffer_pool: HashMap::new(),
                next_buffer_id: 1,
                stats: RuntimeStats::default(),
            })),
            thrash_cooldown,
            generation: AtomicU64::new(1),
        }
    }

    /// Record a verified model file on disk independently of GPU residency.
    pub fn register_verified_disk_model(&self, model: VerifiedDiskModel) {
        let mut inner = self.inner.lock().unwrap();
        inner
            .disk_cache
            .insert((model.model_id.clone(), model.model_version.clone()), model);
    }

    /// Evicting a session from GPU memory never requires re-downloading a verified disk copy.
    pub fn needs_download(&self, model_id: &str, model_version: &str, expected_sha256: &str) -> bool {
        let inner = self.inner.lock().unwrap();
        !inner
            .disk_cache
            .get(&(model_id.to_owned(), model_version.to_owned()))
            .is_some_and(|m| m.sha256 == expected_sha256)
    }

    /// Update the dynamic memory budget (for example, when another Windows app claims VRAM/RAM).
    pub fn set_budget(&self, new_budget_bytes: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.budget_bytes = new_budget_bytes;
        inner.memory_pressure = inner.total_tracked_bytes() >= new_budget_bytes.saturating_mul(85) / 100;
        if inner.total_tracked_bytes() > new_budget_bytes {
            inner.evict_idle_for(0);
        }
    }

    pub fn set_memory_pressure(&self, under_pressure: bool) {
        let mut inner = self.inner.lock().unwrap();
        inner.memory_pressure = under_pressure;
        if under_pressure {
            inner.evict_all_idle();
        }
    }

    pub fn set_interactive_active(&self, active: bool) {
        let mut inner = self.inner.lock().unwrap();
        if active {
            inner.interactive_active += 1;
        } else {
            inner.interactive_active = inner.interactive_active.saturating_sub(1);
        }
    }

    /// Speculative prefetch is blocked during interactive work, memory pressure or eviction thrashing.
    pub fn can_prefetch(&self, key: &SessionKey, estimated_bytes: u64) -> bool {
        let inner = self.inner.lock().unwrap();
        if inner.interactive_active > 0 || inner.memory_pressure {
            return false;
        }
        if inner.resident.contains_key(key) || inner.inflight.contains_key(key) {
            return false;
        }
        if let Some(evicted_at) = inner.evicted_before.get(key) {
            if evicted_at.elapsed() < self.thrash_cooldown {
                return false;
            }
        }
        inner.total_tracked_bytes().saturating_add(estimated_bytes)
            <= inner.budget_bytes.saturating_mul(85) / 100
    }

    /// Acquire a reusable GPU/workspace buffer from the pool, or allocate a fresh one within budget.
    pub fn acquire_buffer(&self, key: BufferKey) -> Result<ReusableBuffer, RuntimeError> {
        let mut inner = self.inner.lock().unwrap();
        if let Some(queue) = inner.buffer_pool.get_mut(&key) {
            if let Some(buf) = queue.pop_front() {
                inner.pooled_buffer_bytes = inner
                    .pooled_buffer_bytes
                    .saturating_sub(buf.key.capacity_bytes);
                inner.stats.buffer_pool_hits += 1;
                inner.update_peak();
                return Ok(buf);
            }
        }
        if !inner.evict_idle_for(key.capacity_bytes) {
            return Err(RuntimeError::MemoryExhausted);
        }
        inner.stats.buffer_pool_misses += 1;
        let id = inner.next_buffer_id;
        inner.next_buffer_id += 1;
        Ok(ReusableBuffer { id, key })
    }

    /// Return a buffer to the pool if budget allows; otherwise release it immediately.
    pub fn release_buffer(&self, buffer: ReusableBuffer) {
        let mut inner = self.inner.lock().unwrap();
        let cap = buffer.key.capacity_bytes;
        if !inner.memory_pressure
            && inner.total_tracked_bytes().saturating_add(cap) <= inner.budget_bytes
        {
            inner.pooled_buffer_bytes = inner.pooled_buffer_bytes.saturating_add(cap);
            inner
                .buffer_pool
                .entry(buffer.key.clone())
                .or_default()
                .push_back(buffer);
            inner.update_peak();
        }
    }

    /// Invalidate cached entries when adapter, driver or runtime changes. In-flight leases finish safely
    /// and are dropped immediately on release.
    pub fn invalidate_adapter(&self, adapter_luid: Option<&str>) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        let mut inner = self.inner.lock().unwrap();
        let mut remove_now = Vec::new();
        for (key, entry) in inner.resident.iter_mut() {
            if key.adapter_luid.as_deref() == adapter_luid {
                if entry.active_leases == 0 {
                    remove_now.push(key.clone());
                } else {
                    entry.invalidated = true;
                }
            }
        }
        for key in remove_now {
            if let Some(entry) = inner.resident.remove(&key) {
                inner.resident_bytes = inner
                    .resident_bytes
                    .saturating_sub(entry.footprint.total_bytes());
                inner.stats.evictions += 1;
            }
        }
        let buf_keys: Vec<BufferKey> = inner
            .buffer_pool
            .keys()
            .filter(|k| k.adapter_luid.as_deref() == adapter_luid)
            .cloned()
            .collect();
        for key in buf_keys {
            if let Some(queue) = inner.buffer_pool.remove(&key) {
                for buf in queue {
                    inner.pooled_buffer_bytes =
                        inner.pooled_buffer_bytes.saturating_sub(buf.key.capacity_bytes);
                }
            }
        }
        inner.update_peak();
    }

    pub fn stats(&self) -> RuntimeStats {
        self.inner.lock().unwrap().stats
    }

    pub fn is_resident(&self, key: &SessionKey) -> bool {
        self.inner
            .lock()
            .unwrap()
            .resident
            .get(key)
            .is_some_and(|e| !e.invalidated)
    }

    /// Acquire or load a model session with singleflight coalescing and LRU memory management.
    pub fn acquire<B: ModelBackend<S>>(
        &self,
        key: SessionKey,
        backend: &B,
        cancel: &CancelToken,
        mut on_stage: impl FnMut(LoadStage),
    ) -> Result<SessionLease<S>, BackendError> {
        if cancel.is_cancelled() {
            return Err(BackendError::Cancelled);
        }

        let (inflight, is_leader, disk_model, gen_before) = {
            let mut inner = self.inner.lock().unwrap();
            let hit = inner
                .resident
                .get(&key)
                .is_some_and(|entry| !entry.invalidated);
            if hit {
                inner.tick += 1;
                let tick = inner.tick;
                let session = {
                    let entry = inner.resident.get_mut(&key).unwrap();
                    entry.active_leases += 1;
                    entry.last_used_tick = tick;
                    Arc::clone(&entry.session)
                };
                inner.stats.cache_hits += 1;
                inner.stats.active_leases += 1;
                on_stage(LoadStage::Ready);
                return Ok(SessionLease {
                    runtime: Arc::clone(&self.inner),
                    key,
                    session,
                    metrics: LoadMetrics {
                        reused_session: true,
                        ..Default::default()
                    },
                    tracked: true,
                });
            }
            if let Some(existing) = inner.inflight.get(&key) {
                let flight = Arc::clone(existing);
                {
                    let mut fstate = flight.state.lock().unwrap();
                    fstate.waiters += 1;
                }
                inner.stats.coalesced_loads += 1;
                (flight, false, None, self.generation.load(Ordering::Acquire))
            } else {
                let flight = Arc::new(InflightLoad {
                    state: Mutex::new(InflightState {
                        waiters: 1,
                        result: None,
                    }),
                    ready: Condvar::new(),
                    shared_cancel: CancelToken::new(),
                });
                inner.inflight.insert(key.clone(), Arc::clone(&flight));
                let disk = inner
                    .disk_cache
                    .get(&(key.model_id.clone(), key.model_version.clone()))
                    .cloned();
                (flight, true, disk, self.generation.load(Ordering::Acquire))
            }
        };

        if !is_leader {
            let mut fstate = inflight.state.lock().unwrap();
            while fstate.result.is_none() {
                if cancel.is_cancelled() {
                    fstate.waiters = fstate.waiters.saturating_sub(1);
                    if fstate.waiters == 0 {
                        inflight.shared_cancel.cancel();
                    }
                    return Err(BackendError::Cancelled);
                }
                let (guard, _) = inflight
                    .ready
                    .wait_timeout(fstate, Duration::from_millis(5))
                    .unwrap();
                fstate = guard;
            }
            let result = fstate.result.clone().unwrap();
            drop(fstate);
            let (session, _footprint, mut metrics) = result?;
            metrics.coalesced = true;
            // Attach our lease to the resident entry created by the leader.
            let mut inner = self.inner.lock().unwrap();
            inner.tick += 1;
            let tick = inner.tick;
            let tracked = if let Some(entry) = inner.resident.get_mut(&key) {
                entry.active_leases += 1;
                entry.last_used_tick = tick;
                inner.stats.active_leases += 1;
                true
            } else {
                false
            };
            on_stage(LoadStage::Ready);
            return Ok(SessionLease {
                runtime: Arc::clone(&self.inner),
                key,
                session,
                metrics,
                tracked,
            });
        }

        // Leader executes the physical load off the runtime lock.
        let load_result = backend.load_and_warmup(&key, disk_model.as_ref(), &inflight.shared_cancel, &mut |stage| {
            if cancel.is_cancelled() {
                let fstate = inflight.state.lock().unwrap();
                if fstate.waiters <= 1 {
                    inflight.shared_cancel.cancel();
                }
            }
            on_stage(stage);
        });

        let final_result: Result<(Arc<S>, MemoryFootprint, LoadMetrics), BackendError> =
            match load_result {
                Ok(loaded) => {
                    let needed = loaded.footprint.total_bytes();
                    let mut inner = self.inner.lock().unwrap();
                    let invalidated_during_load =
                        self.generation.load(Ordering::Acquire) != gen_before;
                    let fits = inner.evict_idle_for(needed);
                    if !fits {
                        inner.inflight.remove(&key);
                        Err(BackendError::OutOfMemory)
                    } else {
                        let was_evicted = inner.evicted_before.contains_key(&key);
                        inner.stats.physical_loads += 1;
                        if was_evicted {
                            inner.stats.reloads += 1;
                        }
                        if loaded.metrics.transfer_bytes > 0 || key.backend != ExecutionBackend::Cpu
                        {
                            inner.stats.weight_uploads += 1;
                            inner.stats.total_transfer_bytes = inner
                                .stats
                                .total_transfer_bytes
                                .saturating_add(loaded.metrics.transfer_bytes);
                        }
                        inner.tick += 1;
                        let tick = inner.tick;
                        let session = Arc::clone(&loaded.session);
                        inner.resident_bytes = inner.resident_bytes.saturating_add(needed);
                        inner.resident.insert(
                            key.clone(),
                            ResidentEntry {
                                session: Arc::clone(&session),
                                footprint: loaded.footprint,
                                active_leases: 1,
                                last_used_tick: tick,
                                invalidated: invalidated_during_load,
                            },
                        );
                        inner.stats.active_leases += 1;
                        inner.update_peak();
                        inner.inflight.remove(&key);
                        Ok((session, loaded.footprint, loaded.metrics))
                    }
                }
                Err(err) => {
                    let mut inner = self.inner.lock().unwrap();
                    inner.inflight.remove(&key);
                    Err(err)
                }
            };

        {
            let mut fstate = inflight.state.lock().unwrap();
            fstate.result = Some(final_result.clone());
            inflight.ready.notify_all();
        }

        let (session, _footprint, metrics) = final_result?;
        if cancel.is_cancelled() {
            // Release our leader lease cleanly via SessionLease Drop.
            let _drop_lease = SessionLease {
                runtime: Arc::clone(&self.inner),
                key,
                session,
                metrics,
                tracked: true,
            };
            return Err(BackendError::Cancelled);
        }
        Ok(SessionLease {
            runtime: Arc::clone(&self.inner),
            key,
            session,
            metrics,
            tracked: true,
        })
    }

    /// Acquire a session across a bounded fallback chain (e.g. DirectML full -> tiled -> CPU).
    /// Handles OOM eviction retry, device loss invalidation and unsupported ops with bounded retries.
    pub fn acquire_with_fallback<B: ModelBackend<S>>(
        &self,
        candidates: &[SessionKey],
        backend: &B,
        cancel: &CancelToken,
        max_attempts: usize,
        mut on_stage: impl FnMut(LoadStage),
    ) -> Result<SessionLease<S>, RuntimeError> {
        let mut attempts = 0usize;
        let mut last_err = RuntimeError::BackendUnavailable("No execution candidates".into());
        let cap = max_attempts.max(1);

        for candidate in candidates {
            let mut retried_oom = false;
            loop {
                if cancel.is_cancelled() {
                    return Err(RuntimeError::Cancelled);
                }
                if attempts >= cap {
                    return Err(last_err);
                }
                attempts += 1;
                match self.acquire(candidate.clone(), backend, cancel, &mut on_stage) {
                    Ok(lease) => return Ok(lease),
                    Err(BackendError::Cancelled) => return Err(RuntimeError::Cancelled),
                    Err(BackendError::OutOfMemory) => {
                        last_err = RuntimeError::MemoryExhausted;
                        if !retried_oom {
                            retried_oom = true;
                            self.inner.lock().unwrap().evict_all_idle();
                            continue;
                        }
                        break;
                    }
                    Err(BackendError::DeviceLost) => {
                        last_err = RuntimeError::DeviceLost;
                        self.invalidate_adapter(candidate.adapter_luid.as_deref());
                        break;
                    }
                    Err(BackendError::UnsupportedOp(msg)) | Err(BackendError::Io(msg)) => {
                        last_err = RuntimeError::BackendUnavailable(msg);
                        break;
                    }
                }
            }
        }
        Err(last_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    struct FakeBackend {
        loads: AtomicU64,
        fail_map: Mutex<HashMap<(ExecutionBackend, u32), VecDeque<BackendError>>>,
        footprint: MemoryFootprint,
        delay: Duration,
    }

    impl FakeBackend {
        fn new(weights_mb: u64) -> Self {
            Self {
                loads: AtomicU64::new(0),
                fail_map: Mutex::new(HashMap::new()),
                footprint: MemoryFootprint {
                    weights_bytes: weights_mb * 1024 * 1024,
                    intermediate_bytes: 16 * 1024 * 1024,
                    workspace_bytes: 8 * 1024 * 1024,
                    io_buffers_bytes: 8 * 1024 * 1024,
                },
                delay: Duration::from_millis(0),
            }
        }

        fn push_failure(&self, backend: ExecutionBackend, width: u32, err: BackendError) {
            self.fail_map
                .lock()
                .unwrap()
                .entry((backend, width))
                .or_default()
                .push_back(err);
        }
    }

    impl ModelBackend<String> for FakeBackend {
        fn load_and_warmup(
            &self,
            key: &SessionKey,
            _disk: Option<&VerifiedDiskModel>,
            cancel: &CancelToken,
            on_stage: &mut dyn FnMut(LoadStage),
        ) -> Result<LoadedSession<String>, BackendError> {
            on_stage(LoadStage::DiskRead);
            if self.delay > Duration::ZERO {
                std::thread::sleep(self.delay);
            }
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            on_stage(LoadStage::Verify);
            on_stage(LoadStage::CreateSession);
            if let Some(err) = self
                .fail_map
                .lock()
                .unwrap()
                .get_mut(&(key.backend, key.input_shape.width))
                .and_then(|q| q.pop_front())
            {
                return Err(err);
            }
            on_stage(LoadStage::UploadWeights);
            on_stage(LoadStage::WarmUp);
            let n = self.loads.fetch_add(1, Ordering::AcqRel) + 1;
            on_stage(LoadStage::Ready);
            Ok(LoadedSession {
                session: Arc::new(format!("{}:{}:{}", key.model_id, key.backend.as_str(), n)),
                footprint: self.footprint,
                metrics: LoadMetrics {
                    disk_read_us: 100,
                    verify_us: 50,
                    session_create_us: 200,
                    gpu_upload_us: if key.backend == ExecutionBackend::DirectMl { 300 } else { 0 },
                    warm_up_us: 150,
                    transfer_bytes: if key.backend == ExecutionBackend::DirectMl {
                        self.footprint.weights_bytes
                    } else {
                        0
                    },
                    reused_session: false,
                    coalesced: false,
                },
            })
        }
    }

    fn key(model: &str, backend: ExecutionBackend, width: u32) -> SessionKey {
        SessionKey {
            model_id: model.into(),
            model_version: "1.0.0".into(),
            runtime_version: "ort-1.20".into(),
            driver_version: "566.14".into(),
            adapter_luid: if backend == ExecutionBackend::DirectMl {
                Some("00000000:00010001".into())
            } else {
                None
            },
            backend,
            precision: if backend == ExecutionBackend::DirectMl {
                Precision::Fp16
            } else {
                Precision::Fp32
            },
            input_shape: InputShape {
                width,
                height: width,
                channels: 3,
            },
        }
    }

    #[test]
    fn concurrent_first_requests_coalesce_and_subsequent_edits_reuse_session() {
        let runtime = Arc::new(ModelRuntime::<String>::new(1024 * 1024 * 1024));
        let mut backend = FakeBackend::new(100);
        backend.delay = Duration::from_millis(35);
        let backend = Arc::new(backend);
        let session_key = key("skin_retouch", ExecutionBackend::DirectMl, 1024);

        let barrier = Arc::new(Barrier::new(4));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let rt = Arc::clone(&runtime);
            let be = Arc::clone(&backend);
            let sk = session_key.clone();
            let bar = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                bar.wait();
                let lease = rt
                    .acquire(sk, be.as_ref(), &CancelToken::new(), |_| {})
                    .unwrap();
                (lease.session().clone(), lease.metrics())
            }));
        }
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(backend.loads.load(Ordering::Acquire), 1);
        for (sess, _) in &results {
            assert_eq!(sess, &results[0].0);
        }
        let stats = runtime.stats();
        assert_eq!(stats.physical_loads, 1);
        assert_eq!(stats.weight_uploads, 1);
        assert!(stats.coalesced_loads >= 1);

        // Repeated request reuses the resident session without reloading or uploading weights.
        let reused = runtime
            .acquire(session_key, backend.as_ref(), &CancelToken::new(), |_| {})
            .unwrap();
        assert!(reused.metrics().reused_session);
        assert_eq!(runtime.stats().physical_loads, 1);
        assert_eq!(runtime.stats().cache_hits, 1);
    }

    #[test]
    fn evicts_idle_sessions_under_pressure_without_evicting_inflight_or_re_downloading_disk() {
        // Each model footprint is 100 + 32 = 132 MiB; budget 280 MiB fits 2 models, not 3.
        let runtime = ModelRuntime::<String>::new(280 * 1024 * 1024);
        let backend = FakeBackend::new(100);
        runtime.register_verified_disk_model(VerifiedDiskModel {
            model_id: "m1".into(),
            model_version: "1.0.0".into(),
            sha256: "abc123".into(),
            path: PathBuf::from("/cache/m1.onnx"),
            size_bytes: 100 * 1024 * 1024,
        });

        let k1 = key("m1", ExecutionBackend::DirectMl, 512);
        let k2 = key("m2", ExecutionBackend::DirectMl, 512);
        let k3 = key("m3", ExecutionBackend::DirectMl, 512);

        // Load m1 and release it (now idle LRU).
        {
            let _l1 = runtime
                .acquire(k1.clone(), &backend, &CancelToken::new(), |_| {})
                .unwrap();
        }
        // Load m2 and HOLD the lease in flight.
        let l2 = runtime
            .acquire(k2.clone(), &backend, &CancelToken::new(), |_| {})
            .unwrap();
        // Loading m3 must evict idle m1 and preserve in-flight m2.
        let l3 = runtime
            .acquire(k3.clone(), &backend, &CancelToken::new(), |_| {})
            .unwrap();
        assert!(!runtime.is_resident(&k1));
        assert!(runtime.is_resident(&k2));
        assert!(runtime.is_resident(&k3));
        assert_eq!(runtime.stats().evictions, 1);
        assert!(runtime.stats().peak_resident_bytes <= 280 * 1024 * 1024);
        // Disk copy of m1 remains verified, so GPU eviction never triggers a CDN re-download.
        assert!(!runtime.needs_download("m1", "1.0.0", "abc123"));
        // Speculative prefetch for recently evicted m1 is blocked by thrash cooldown.
        assert!(!runtime.can_prefetch(&k1, 132 * 1024 * 1024));

        // While BOTH m2 and m3 are in flight, loading a 4th model fails cleanly with OutOfMemory
        // rather than evicting an in-flight session.
        let k4 = key("m4", ExecutionBackend::DirectMl, 512);
        let oom = runtime.acquire(k4, &backend, &CancelToken::new(), |_| {});
        assert!(matches!(oom, Err(BackendError::OutOfMemory)));
        assert!(runtime.is_resident(&k2));
        assert!(runtime.is_resident(&k3));
        drop(l2);
        drop(l3);
    }

    #[test]
    fn bounded_recovery_handles_device_loss_and_oom_falling_back_to_cpu() {
        let runtime = ModelRuntime::<String>::new(512 * 1024 * 1024);
        let backend = FakeBackend::new(100);
        let gpu_full = key("matting", ExecutionBackend::DirectMl, 2048);
        let gpu_tile = key("matting", ExecutionBackend::DirectMl, 512);
        let cpu_tile = key("matting", ExecutionBackend::Cpu, 512);

        // GPU full hits OOM twice (initial + retry after idle eviction), tiled hits DeviceLost, CPU succeeds.
        backend.push_failure(ExecutionBackend::DirectMl, 2048, BackendError::OutOfMemory);
        backend.push_failure(ExecutionBackend::DirectMl, 2048, BackendError::OutOfMemory);
        backend.push_failure(ExecutionBackend::DirectMl, 512, BackendError::DeviceLost);

        let lease = runtime
            .acquire_with_fallback(
                &[gpu_full, gpu_tile, cpu_tile.clone()],
                &backend,
                &CancelToken::new(),
                6,
                |_| {},
            )
            .unwrap();
        assert_eq!(lease.key().backend, ExecutionBackend::Cpu);
        assert_eq!(lease.key(), &cpu_tile);

        // Reusable buffer pool reuses compatible allocations.
        let bkey = BufferKey {
            adapter_luid: None,
            backend: ExecutionBackend::Cpu,
            capacity_bytes: 16 * 1024 * 1024,
        };
        let buf = runtime.acquire_buffer(bkey.clone()).unwrap();
        let buf_id = buf.id;
        runtime.release_buffer(buf);
        let reused = runtime.acquire_buffer(bkey).unwrap();
        assert_eq!(reused.id, buf_id);
        assert_eq!(runtime.stats().buffer_pool_hits, 1);
    }

    #[test]
    fn invalidation_waits_for_inflight_lease_and_evicts_on_drop() {
        let runtime = ModelRuntime::<String>::new(512 * 1024 * 1024);
        let backend = FakeBackend::new(64);
        let gpu_key = key("face_align", ExecutionBackend::DirectMl, 512);

        let lease = runtime
            .acquire(gpu_key.clone(), &backend, &CancelToken::new(), |_| {})
            .unwrap();
        runtime.invalidate_adapter(gpu_key.adapter_luid.as_deref());
        // Marked invalidated, so new callers will not reuse it, while active lease stays intact.
        assert!(!runtime.is_resident(&gpu_key));
        assert_eq!(runtime.stats().active_leases, 1);
        drop(lease);
        // Once released, memory is freed completely.
        assert_eq!(runtime.stats().active_leases, 0);
        assert_eq!(runtime.stats().current_resident_bytes, 0);
    }
}
