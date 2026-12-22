# PK-Foto development brief

## Project goal

Port LK Magic to a standalone Windows and macOS application named **PK-Foto**. Preserve all existing user-facing features and workflows. The partial editor in this repository is a starting point. Use the original application as the reference for feature parity.

## User requirements

- **Technology.** Use Tauri and Rust for the desktop application. Replace Electron and use native platform capabilities where appropriate.
- **Branding.** Use PK-Foto throughout the application, installer, icons, release artifacts and update prompts.
- **Windows first.** Prioritize Windows x64 for development, release, QA and benchmarks. Keep macOS Apple Silicon and Intel in scope for the next phase. Windows releases must not depend on Mac builds.
- **AI performance.** Optimize GPU model loading, reuse and memory management for each machine. Keep editing responsive during inference and batch export while preserving full-resolution quality. Follow the [AI performance specification](ai-performance.md) for all AI features.
- **Installer size.** Keep release installers as small as possible. Host optional and large downloadable resources on a CDN backed by Cloudflare R2. Download required packages during installation. Measure installer size and additional download size separately. No numeric size limit has been specified.
- **Mandatory updates.** Require users to update whenever a newer release is available. Install the update in place without asking users to uninstall or reinstall the application. Every update must clean up unused files, superseded packs or models, temporary artifacts and empty leftover directories so disk usage never bloats across upgrades; follow the [update cleanup specification](update-cleanup.md).
- **Localization.** Ship only English and Vietnamese. Default to English on first use and remember the user's selection. Keep translations separate from application logic so more languages can be added later.
- **Licensing.** Require an activation key before use, enforce expiry and bind each key to one machine. See the [licensing specification](licensing.md) for the proposed design and acceptance tests.

## Repository and coding rules

- Keep PK-Foto in its own Git repository (default branch `master`) alongside the original LK Magic-WIN directory. Keep development changes in PK-Foto.
- Organize the repository by responsibility. Keep frontend code in `web/`, native code in `src-tauri/`, packaging tools in `scripts/`, tests in `tests/` and project documentation in `docs/`.
- Write all source code comments in English. Put user-facing translations in the locale resources.
- Use Git to track source, configuration, dependency lockfiles, tests and documentation. Maintain `.gitignore` for CDN payloads, downloadable models, generated installers, build outputs and local secrets. Keep the scripts and metadata needed to reproduce or retrieve those assets in Git.
- Maintain [the development checklist](../docs/checklist.md). Mark completed work with `[x]` and outstanding work with `[ ]`. Track implementation, testing on each target platform and publication separately.

## Continuing development

1. Read the [checklist](../docs/checklist.md) and [project README](../README.md). Check Git status and inspect the relevant implementation before choosing the next task.
2. For feature parity work, compare the same inputs and workflows against LK Magic. The extracted `app.asar/` and packaged `resources/app.asar` differ. Record which reference was used and any unresolved discrepancies.
3. Run the relevant tests and update the checklist with what was verified. Distinguish mocked checks, compilation checks and real installation or upgrade tests.

## Open implementation decisions

These notes describe the initial prototype and are subject to change. Consult the checklist for current progress.

- Windows NSIS calls the pack loader during installation. Startup retries if the cache is missing or invalid. Online installation and upgrade tests on Windows remain outstanding.
- The Windows client checks for updates at startup, on return to the foreground and during online license renewal. It blocks access when the check fails. The user requires mandatory upgrades when a newer release exists. The polling interval and behavior during network outages are implementation choices.
- Use the [Windows inventory](../docs/windows-inventory.md) as the initial reference. Verify dynamically resolved interfaces against the packaged app. Keep missing features visible in the checklist. Report benchmark boundaries as described in [performance notes](../docs/performance.md).
