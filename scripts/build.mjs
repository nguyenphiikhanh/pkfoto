import { digest } from "./pack.mjs";
import { spawnSync } from "node:child_process";
const {
  PK_CDN: url,
  PK_PUBLIC_KEY: pubkey,
  TAURI_SIGNING_PRIVATE_KEY: key,
} = process.env;
if (!url || !/^https:\/\/[\w.-]+$/.test(url) || !pubkey || !key)
  throw Error("Missing HTTPS CDN origin or signing keys");
process.env.PK_PACK_HASH = digest;
const config = {
  bundle: { createUpdaterArtifacts: true },
  plugins: {
    updater: {
      pubkey: pubkey.trim(),
      endpoints: [url + "/latest.json"],
      windows: { installMode: "passive" },
    },
  },
};
const target = { win32: "nsis", darwin: "app,dmg" }[process.platform];
if (!target) throw Error("Build on Windows or macOS");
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
  { stdio: "inherit" },
);
process.exit(result.status ?? 1);
