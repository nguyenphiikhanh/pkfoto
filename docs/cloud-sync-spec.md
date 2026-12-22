# PK-Foto Local-First & Cloud Sync Scope

This document defines the boundary between PK-Foto's standalone desktop editor, its independent activation service, and optional future cloud services corresponding to LK Magic's `cloud-space:*`, `login:*` and `preset:*` IPC channels ([windows-inventory.md](windows-inventory.md)).

## Architectural principles

1. **Local-first editing.** Importing, previewing, adjusting, retouching, color matching, tethered capture and batch exporting must operate entirely on local files without uploading customer photos to any external server.
2. **Independent licensing.** Device activation, renewal and revocation remain strictly separated in the standalone licensing service ([licensing.md](licensing.md)). Optional cloud sign-in never replaces activation-key verification.
3. **Explicit user consent for cloud transfers.** No photo, preset or project metadata leaves the user's computer unless the user explicitly invokes an export/sync action.

## Migration mapping from LK Magic cloud channels

| LK Magic area | Channels in inventory | PK-Foto scope & replacement |
| --- | --- | --- |
| Account & enterprise auth | `login:*`, `system:get-user-data`, `system:verify-enterprise`, `system:query-user-ticket` | Replaced for standalone desktop access by hardware-bound activation keys (`license::authorize`). Optional PK-Foto Cloud account sign-in is deferred to a future server release. |
| Preset sharing & sync | `preset:share-token`, `preset:token-import`, `preset:get-server-preset-*` | Local named presets and portable JSON bundle import/export are shipped today (`web/presets.mjs`). Optional cloud preset sync will reuse the same `pk-foto-presets-v1` JSON schema over authenticated HTTPS. |
| Cloud storage & shared albums | `cloud-space:*`, `select-image:*`, `pan-share-import:*` | Out of scope for offline desktop v0.1.0. Any future cloud album/selection delivery will be designed as an opt-in backend module backed by private storage, never bundled into the core updater/R2 public bucket. |
| Telemetry & crash logs | `log:save-log-to-local`, `system:get-fault-reporting`, `system:stat-system-info` | Replaced by local-only diagnostics (Hardware & AI runtime status panel) with zero automatic background telemetry. |
