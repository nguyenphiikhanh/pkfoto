# AI model loading and GPU performance

## Goal

Apply this specification to every AI feature, starting with Windows x64. Minimize the wait for the first useful preview and keep interactions smooth while switching photos, adjusting effects or exporting a batch. Optimize for the hardware available on the user's machine. Preserve final image quality and keep memory use bounded.

When goals compete, protect the user's edits and output quality first. During editing, prioritize the latest visible preview. When the editor is idle, use spare capacity to improve export throughput or prepare the next likely model.

## Model lifecycle

- Keep model downloads, disk reads, verification, session creation, GPU uploads and warm-up off the UI thread. Show progress for a cold load and allow cancellation. Opening the editor must not require loading every AI model.
- Load a model on demand. Prefetch only when the next use is likely and memory and compute budgets allow it. Stop speculative work when interactive requests arrive or memory pressure rises.
- Share concurrent requests for the same model load. Cache ready sessions and reusable buffers by model version, adapter, execution backend, precision and compatible input shape. Reuse them across photos and preview updates. Invalidate incompatible entries when the model, runtime, adapter or driver changes.
- Avoid uploading unchanged weights or moving intermediate images between CPU and GPU unnecessarily. Measure transfer time and bytes. Reuse compatible GPU buffers across processing stages where supported.
- Keep models on disk independently of GPU residency. Evicting an active model from GPU memory must not trigger another CDN download when a verified local copy exists. When an application update supersedes or retires a model version, delete the unused model files and obsolete compiled caches on disk per the [update cleanup specification](update-cleanup.md).

## Hardware and scheduling

- Detect available adapters, supported operations, memory budgets and CPU capabilities. Evaluate integrated and discrete GPUs, including hybrid laptops. Select the fastest stable configuration for each workload using measured latency, memory use and output quality.
- Account for weights, intermediate tensors, temporary workspace, input and output buffers, and concurrent tasks. Reserve headroom for Windows, the display and the editor. On integrated GPUs, account for shared system memory. Reassess budgets when other programs consume memory.
- Bound queues and concurrency. Coalesce rapid slider changes and discard stale results using photo and edit revision IDs. Background exports must yield capacity to interactive previews and continue making progress.
- Under memory pressure, stop prefetching, reduce concurrency or batch size, then release idle sessions and buffers. Never evict resources still in flight. Use smaller preview resolutions or tiled execution only where model behavior permits it. Validate tile boundaries.
- On allocation failure, device loss or unsupported operations, retry with a lower-memory configuration or a compatible backend, including CPU where available. Bound retries, preserve edits and pending jobs, and report unrecoverable errors in English and Vietnamese.
- Export from the full-resolution source. Validate reduced precision, quantization and alternative backends against a reference output before enabling them. A preview shortcut must never silently reduce export quality.

## Windows acceptance tests

Use the same images, settings, model versions and power mode for each comparison. Record GPU, driver, available memory, CPU, RAM, backend, precision, image dimensions and competing workloads. Test integrated graphics, constrained and higher-memory discrete GPUs, and CPU fallback. Include NVIDIA, AMD and Intel hardware where available.

| Scenario | Evidence required |
| --- | --- |
| First use with a verified model on disk | Time disk read, session creation, GPU transfer, warm-up and time to first visible result separately. Measure network download separately on a clean install. |
| Repeated use and concurrent first requests | Count physical loads, sessions and weight uploads. Concurrent requests share one load. Repeated edits reuse the resident model until eviction or invalidation. |
| Rapid slider changes and photo switching | Report median and p95 input-to-visible-preview latency, p95 UI frame time and dropped frames. Verify the latest edit wins and the UI remains responsive during loading. |
| Editing during batch export | Compare preview latency with and without export. Record images per minute, peak GPU memory, private RAM and CPU load. Verify the export queue advances. |
| Repeated model switching under pressure | Record evictions, reloads, transfer volume and memory after warm-up. Verify bounded memory, no repeated load and eviction loop, and recovery after memory pressure subsides. |
| GPU failure or unavailable acceleration | Verify bounded recovery, preserved edits, resumable jobs and a clear error when no backend works. |
| Quality comparison | Compare full-resolution results against reference images, including skin detail, hair edges, masks and tile seams. Record per-feature quality tolerances. |

Establish latency and memory budgets per feature and hardware class from Windows measurements. No universal FPS or VRAM threshold is assumed. Record baselines, regressions and trade-offs in the [performance report](../docs/performance.md). Compare with LK Magic only for equivalent operations and comparable output quality. Keep untested hardware and unresolved regressions visible in the [checklist](../docs/checklist.md).
