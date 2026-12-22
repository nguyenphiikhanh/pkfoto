// Release preflight validator: checks version parity across manifests, production HTTPS origins,
// updater signing presence, gitignore hygiene and application identifier confirmation.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { httpsOrigin } from "./installer.mjs";

function readCargoVersion(tomlPath) {
  const text = readFileSync(tomlPath, "utf8");
  const match = /^version\s*=\s*"([^"]+)"/m.exec(text);
  if (!match) throw new Error("Missing version in " + tomlPath);
  return match[1];
}

export function runReleasePreflight(
  repoRoot,
  env = {},
  {
    requireSigning = false,
    requireFinalIdentifier = false,
    allowTestOrigins = false,
  } = {},
) {
  const pkg = JSON.parse(readFileSync(join(repoRoot, "package.json"), "utf8"));
  const lock = JSON.parse(readFileSync(join(repoRoot, "package-lock.json"), "utf8"));
  const tauri = JSON.parse(
    readFileSync(join(repoRoot, "src-tauri/tauri.conf.json"), "utf8"),
  );
  const cargoVersion = readCargoVersion(join(repoRoot, "src-tauri/Cargo.toml"));
  const coreVersion = readCargoVersion(
    join(repoRoot, "src-tauri/photo-core/Cargo.toml"),
  );

  const versions = {
    "package.json": pkg.version,
    "package-lock.json": lock.version,
    "package-lock.json[root]": lock.packages?.[""]?.version,
    "src-tauri/tauri.conf.json": tauri.version,
    "src-tauri/Cargo.toml": cargoVersion,
    "src-tauri/photo-core/Cargo.toml": coreVersion,
  };
  const unique = new Set(Object.values(versions));
  if (unique.size !== 1 || !pkg.version) {
    throw new Error("Version mismatch across manifests: " + JSON.stringify(versions));
  }

  const warnings = [];
  if (tauri.identifier === "app.pkfoto.desktop") {
    if (requireFinalIdentifier) {
      throw new Error(
        "Temporary identifier app.pkfoto.desktop must be confirmed or updated before release",
      );
    }
    warnings.push("App identifier is still temporary default: app.pkfoto.desktop");
  }

  const gitignore = readFileSync(join(repoRoot, ".gitignore"), "utf8");
  for (const rule of ["*.key*", "*.pem", "/cdn/", "/artifacts/"]) {
    if (!gitignore.includes(rule)) {
      throw new Error("Missing required .gitignore pattern: " + rule);
    }
  }

  const checkOrigin = (name) => {
    const origin = httpsOrigin(env[name], name);
    const host = new URL(origin).hostname;
    if (
      !allowTestOrigins &&
      (host.endsWith(".invalid") || host === "localhost" || host === "127.0.0.1")
    ) {
      throw new Error(`${name} must not use a test/local origin in production: ${origin}`);
    }
    return origin;
  };

  let cdn = null;
  let licenseUrl = null;
  if (env.PK_CDN || requireSigning) cdn = checkOrigin("PK_CDN");
  if (env.PK_LICENSE_URL || requireSigning) licenseUrl = checkOrigin("PK_LICENSE_URL");

  if (requireSigning) {
    if (!env.PK_PUBLIC_KEY?.trim() || !env.TAURI_SIGNING_PRIVATE_KEY?.trim()) {
      throw new Error("Missing PK_PUBLIC_KEY or TAURI_SIGNING_PRIVATE_KEY");
    }
  }

  return {
    version: pkg.version,
    identifier: tauri.identifier,
    cdn,
    licenseUrl,
    warnings,
  };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const result = runReleasePreflight(process.cwd(), process.env, {
    requireSigning: process.argv.includes("--check-signing"),
    requireFinalIdentifier: process.argv.includes("--require-final-id"),
    allowTestOrigins: process.argv.includes("--allow-test-origins"),
  });
  console.log(JSON.stringify(result, null, 2));
}
