// Validate staged CDN artifacts and emit or execute an ordered Cloudflare R2 upload plan.
// Always uploads immutable packs/releases first, verifies hashes, excludes dev.json,
// sets no-store on update manifests and publishes latest.json strictly last.
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { existsSync, globSync, readFileSync, statSync } from "node:fs";
import { relative, resolve } from "node:path";
import { httpsOrigin } from "./installer.mjs";

const IMMUTABLE_CACHE = "public, max-age=31536000, immutable";
const MANIFEST_CACHE = "no-store, no-cache, must-revalidate";

function contentType(key) {
  if (key.endsWith(".json")) return "application/json; charset=utf-8";
  if (key.endsWith(".exe")) return "application/vnd.microsoft.portable-executable";
  if (key.endsWith(".dmg")) return "application/x-apple-diskimage";
  if (key.endsWith(".tar.gz")) return "application/gzip";
  return "application/octet-stream";
}

function sha256File(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

export function buildPublishPlan(cdnDir, cdnOrigin) {
  const origin = httpsOrigin(cdnOrigin, "PK_CDN");
  const root = resolve(cdnDir);
  if (!existsSync(root)) throw new Error("Staging directory not found: " + root);

  const files = globSync(root + "/**/*")
    .filter((f) => statSync(f).isFile())
    .map((f) => ({
      file: f,
      key: relative(root, f).replaceAll("\\", "/"),
    }))
    .filter(({ key }) => key !== "dev.json")
    .sort((a, b) => a.key.localeCompare(b.key));

  const byKey = new Map(files.map((item) => [item.key, item.file]));
  if (!byKey.has("latest.json")) {
    throw new Error("Missing staged latest.json");
  }

  // Validate update manifests and confirm every referenced URL points to a staged non-empty file.
  const updateManifestKeys = ["latest.json", "latest-macos.json"].filter((k) =>
    byKey.has(k),
  );
  for (const manifestKey of updateManifestKeys) {
    const manifest = JSON.parse(readFileSync(byKey.get(manifestKey), "utf8"));
    if (!manifest.version || !manifest.platforms || !Object.keys(manifest.platforms).length) {
      throw new Error("Invalid update manifest: " + manifestKey);
    }
    for (const [target, entry] of Object.entries(manifest.platforms)) {
      if (!entry.signature?.trim()) {
        throw new Error(`Missing signature for ${target} in ${manifestKey}`);
      }
      if (!entry.url?.startsWith(origin + "/")) {
        throw new Error(`URL origin mismatch for ${target} in ${manifestKey}`);
      }
      const refKey = entry.url.slice(origin.length + 1);
      const refFile = byKey.get(refKey);
      if (!refFile || !statSync(refFile).size) {
        throw new Error(`Manifest ${manifestKey} references missing/empty file: ${refKey}`);
      }
    }
  }

  // Validate content-addressed packs and platform assets against their filenames.
  for (const { key, file } of files) {
    const size = statSync(file).size;
    if (!size) throw new Error("Empty staged file: " + key);
    const packMatch = /^([0-9a-f]{64})\.json$/.exec(key);
    if (packMatch && sha256File(file) !== packMatch[1]) {
      throw new Error("Pack digest mismatch for " + key);
    }
    const assetMatch = /^assets\/([0-9a-f]{64})$/.exec(key);
    if (assetMatch && sha256File(file) !== assetMatch[1]) {
      throw new Error("Asset digest mismatch for " + key);
    }
  }

  // Validate platform asset manifests if present.
  const assetManifestKeys = files
    .map((f) => f.key)
    .filter((k) => /^assets-[a-z0-9_-]+\.json$/.test(k));
  for (const manifestKey of assetManifestKeys) {
    const manifest = JSON.parse(readFileSync(byKey.get(manifestKey), "utf8"));
    for (const pack of manifest.packs || []) {
      if (!pack.url?.startsWith(origin + "/")) {
        throw new Error(`Asset URL mismatch in ${manifestKey}: ${pack.id}`);
      }
      const refKey = pack.url.slice(origin.length + 1);
      const refFile = byKey.get(refKey);
      if (!refFile || statSync(refFile).size !== pack.bytes) {
        throw new Error(`Asset manifest ${manifestKey} references missing/mismatched file: ${refKey}`);
      }
    }
  }

  const updateSet = new Set(updateManifestKeys);
  const assetManifestSet = new Set(assetManifestKeys);
  const phaseOf = (key) => {
    if (updateSet.has(key)) return 3;
    if (assetManifestSet.has(key)) return 2;
    return 1;
  };

  return files
    .map(({ key, file }) => {
      const phase = phaseOf(key);
      return {
        phase,
        key,
        file,
        bytes: statSync(file).size,
        contentType: contentType(key),
        cacheControl: phase === 1 ? IMMUTABLE_CACHE : MANIFEST_CACHE,
        url: origin + "/" + key,
      };
    })
    .sort((a, b) => a.phase - b.phase || a.key.localeCompare(b.key));
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const dryRun = process.argv.includes("--dry-run");
  const bucket = process.env.PK_R2_BUCKET?.trim();
  const plan = buildPublishPlan(process.env.PK_CDN_DIR || "cdn", process.env.PK_CDN);
  if (dryRun) {
    console.log(JSON.stringify(plan, null, 2));
  } else {
    if (!bucket) throw new Error("Set PK_R2_BUCKET or pass --dry-run");
    for (const item of plan) {
      const res = spawnSync(
        "wrangler",
        [
          "r2",
          "object",
          "put",
          `${bucket}/${item.key}`,
          "--file",
          item.file,
          "--content-type",
          item.contentType,
          "--cache-control",
          item.cacheControl,
        ],
        { stdio: "inherit" },
      );
      if (res.error) throw res.error;
      if (res.status !== 0) {
        throw new Error(`Failed uploading ${item.key} (exit ${res.status})`);
      }
    }
    console.log(`Published ${plan.length} objects to R2 bucket ${bucket}`);
  }
}
