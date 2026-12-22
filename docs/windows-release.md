# PK-Foto Windows x64 release

Windows x64 is the first release target. Use Node.js 22.14 or newer, Rust stable with the MSVC toolchain, Windows SDK, Visual Studio C++ Build Tools and WebView2.

## Build and stage

1. Set public HTTPS origins in `PK_CDN` and `PK_LICENSE_URL`. Use lowercase DNS names without credentials, paths, query strings or trailing slashes. Configure `PK_PUBLIC_KEY` with the updater public key. Supply `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` as secrets on the signing runner. Do not expose R2 write credentials to the app.
2. Run the manual **Desktop** workflow. The default builds only Windows x64. For a local Windows build run `npm ci`, `npm test`, `node scripts/installer.test.mjs` and `npm run build`.
3. The Windows job installs the generated NSIS package on a disposable runner using a preloaded color pack. Its summary records installer bytes, installed directory bytes and pack bytes. This test excludes network transfers, shared WebView2 files and AI assets. It does not exercise online activation.
4. The stage job collects the output as the **r2** artifact. For local staging copy the installer and its matching `.exe.sig` from `src-tauri/target/release/bundle/nsis/` into a clean `artifacts/windows-x86_64/`. Run `node scripts/stage.mjs`. The output is in `cdn/`. Exclude `dev.json`, stale releases and old manifests when publishing from a local working directory.
5. Before distributing to users, configure and verify Windows Authenticode signing. The updater signature is a separate mechanism. Run Windows integration tests, validate the staged `cdn/` tree with `node scripts/publish-r2.mjs --dry-run` (verifying SHA-256 digests, `immutable` cache headers for packs/releases and `no-store` for manifests, excluding `dev.json`), then publish with `PK_R2_BUCKET=<bucket> node scripts/publish-r2.mjs` so `latest.json` is uploaded strictly last. Keep older pack objects available to existing installs. Staging alone does not publish anything.

## Installation and recovery

The per-user NSIS [post-install hook](../src-tauri/windows/installer-hooks.nsh) calls the installed binary with `--prepare-packs`. It waits for the same Rust loader used at startup. The loader checks the pinned SHA-256 digest, caches the pack in the local app data directory, and then prunes obsolete pack hashes, retired model caches, temporary staging files and empty managed subdirectories without touching user edits, presets or `license.id`. A network or validation error leaves installation intact without deleting existing verified assets. Startup retries and the editor remains locked until required data is valid. The hook runs during fresh installs and updater installs. When a future release removes bundled binaries, DLLs or subdirectories from `$INSTDIR`, add explicit cleanup entries in `installer-hooks.nsh` per the [update cleanup specification](../.agent/update-cleanup.md). See the [Tauri NSIS installer template](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi) for the hook location and executable path.

Before release, test a fresh Windows user with an empty cache against a staging CDN (or run `./scripts/verify-windows-install.ps1` on a clean Windows VM). Confirm the expected pack is downloaded during installation and re-used at startup. Test a corrupt cache, a mismatched CDN object, an offline install followed by online recovery, and an in-place upgrade with a new pack and a retired file to verify zero leftover files or empty folders remain. Record actual network bytes, including the WebView2 bootstrapper if needed.

## Optional macOS builds

Enable `include_macos` to also build both Mac targets. Use `node scripts/stage.mjs --include-macos` for equivalent local staging with both Mac artifact directories present. These builds read `latest-macos.json`, so Windows-only releases leave the Mac update stream intact. The NSIS installer hook is specific to Windows.

## Windows Download Manager

The separate debug configuration src-tauri/staging.json builds an unsigned per-user staging installer with its own product name, executable and app data directory. The staging workflow uses a fresh GitHub-hosted runner and does not publish artifacts. The installer hook waits for --prepare-packs. An offline installation defers downloads until startup. A successful installer exit alone does not prove that assets are available.

For production builds, set PK_ASSET_ORIGIN at compile time to the HTTPS asset endpoint including its path prefix (without a trailing slash) to opt into the same manager. Keep PK_CDN for the updater. Without PK_ASSET_ORIGIN the original release color-pack flow remains active. Maintain the embedded manifest in worker/manifest.json as a fallback and the native DLL pins in ultra.rs. Validate the production origin and manifest before signing. The debug staging endpoint must not be used for production.

The model downloader permits at most two simultaneous requests within a portrait request. It reuses existing local or verified cached files and serializes competing portrait requests. Only approved models should be listed on a public Worker.
