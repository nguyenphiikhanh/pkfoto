import { digest } from "./pack.mjs";
import { spawnSync } from "node:child_process";
import { buildConfig } from "./installer.mjs";

const config = buildConfig(process.platform, process.env);
const target = process.platform === "win32" ? "nsis" : "app,dmg";
const result = spawnSync(
  process.execPath,
  [
    "node_modules/@tauri-apps/cli/tauri.js",
    "build",
    "--bundles",
    target,
    "--config",
    JSON.stringify(config),
  ],
  { stdio: "inherit", env: { ...process.env, PK_PACK_HASH: digest } },
);
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
