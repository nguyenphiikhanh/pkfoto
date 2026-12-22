# Update cleanup and zero-bloat storage

## Goal

Every PK-Foto update must leave the machine clean. Upgrading in place from any older version must remove obsolete files, superseded packs or models, orphaned temporary files and empty leftover directories so repeated updates never accumulate disk bloat.

## Cleanup scope

- **Application install directory.** Remove executables, DLLs, native runtimes, bundled resources and empty subdirectories that belonged to an earlier version and are no longer shipped by the current release. On Windows NSIS in-place upgrades, explicitly prune removed files and empty subdirectories from `$INSTDIR` via the installer hook or version manifest. On macOS, replace the `.app` bundle cleanly without leaving previous bundle copies behind.
- **Managed downloadable packs and models.** Store packs (`packs/`) and downloadable AI models (`models/`) by content hash or versioned manifest. After the current version's required assets are verified on disk, delete every unreferenced or superseded pack, model file, runtime cache and compiled shader/session cache not referenced by the active release.
- **Temporary and updater staging files.** Delete orphaned temporary files (such as interrupted downloads, `.tmp*`, `*.part`) and completed updater staging artifacts in PK-Foto-managed directories. Prune empty managed subdirectories afterwards.

## Safety invariants

- **Verify before deleting.** Delete superseded packs, models or caches only after the new release's required assets are present and SHA-256 verified, so a failed download or interrupted update cannot strand the user.
- **Never touch user data.** Cleanup must strictly preserve user photos, export folders, presets, color reference library, active session and export queue (`photos.json`), active activation state (`license.id`) and language preference.
- **Containment and link safety.** Operate strictly inside PK-Foto-owned directories. Never follow symbolic links, directory junctions or Windows reparse points during traversal or deletion.
- **Idempotent execution.** Run managed cache cleanup both during installation (`--prepare-packs` post-install hook) and on startup once active assets are verified, so crashed runs or partial installs still self-heal on the next launch.

## Acceptance tests

| Scenario | Evidence required |
| --- | --- |
| In-place upgrade with changed pack hash | After upgrading from vN to vN+1, only the vN+1 pack hash exists under `packs/`; the vN pack and any temp files are deleted. |
| In-place upgrade removing an old file or subdirectory | File tree diff of the install directory after upgrading vN -> vN+1 matches a fresh install of vN+1, with zero leftover files or empty directories. |
| Model update or retirement | After activating a newer model version, superseded model files and obsolete GPU/session caches on disk are removed while disk usage stays bounded. |
| Failed download or interrupted update | Corrupt or interrupted downloads leave no orphaned temp files and keep the active verified assets intact. |
| User state preservation | Across upgrades and cleanups, presets, color library, active license binding, language choice and pending export queue remain intact. |
