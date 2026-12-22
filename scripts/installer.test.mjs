import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { buildConfig } from "./installer.mjs";
import { buildPublishPlan } from "./publish-r2.mjs";
import { runReleasePreflight } from "./release-preflight.mjs";

const env = {
  PK_CDN: "https://cdn.example.invalid",
  PK_LICENSE_URL: "https://api.example.invalid",
  PK_PUBLIC_KEY: "test-public-key",
  TAURI_SIGNING_PRIVATE_KEY: "test-private-key",
};
test("NSIS installs per user, prepares packs and only embeds public config", () => {
  const config = buildConfig("win32", env);
  const nsis = config.bundle.windows.nsis;
  assert.equal(nsis.installMode, "currentUser");
  const hook = readFileSync(
    new URL("../src-tauri/" + nsis.installerHooks, import.meta.url),
    "utf8",
  );
  assert.match(hook, /NSIS_HOOK_POSTINSTALL/);
  assert.match(hook, /ExecWait .*--prepare-packs/);
  assert.equal(
    config.plugins.updater.endpoints[0],
    env.PK_CDN + "/latest.json",
  );
  assert.ok(!JSON.stringify(config).includes(env.TAURI_SIGNING_PRIVATE_KEY));
  assert.equal(
    buildConfig("darwin", env).plugins.updater.endpoints[0],
    env.PK_CDN + "/latest-macos.json",
  );
});
test("release requires valid origins and updater signing keys", () => {
  for (const k of Object.keys(env))
    assert.throws(() => buildConfig("win32", { ...env, [k]: "" }));
  for (const value of [
    "http://a.invalid",
    "https://a.invalid/",
    "https://user:pass@a.invalid",
    "https://a.invalid/api",
  ]) {
    for (const key of ["PK_CDN", "PK_LICENSE_URL"])
      assert.throws(() => buildConfig("win32", { ...env, [key]: value }));
  }
});
function artifacts(t) {
  const cwd = mkdtempSync(join(tmpdir(), "pk-foto-installer-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  mkdirSync(join(cwd, "src-tauri"));
  writeFileSync(
    join(cwd, "src-tauri/tauri.conf.json"),
    JSON.stringify({ version: "1.2.3" }),
  );
  return {
    add(target, signature = "signed") {
      const dir = join(cwd, "artifacts", target, "bundle");
      mkdirSync(dir, { recursive: true });
      const mac = target.startsWith("darwin");
      const bin = join(dir, mac ? "test.app.tar.gz" : "test.exe");
      writeFileSync(bin, target);
      writeFileSync(bin + ".sig", signature);
      if (mac) writeFileSync(join(dir, "test.dmg"), "disk image");
    },
    run(...args) {
      return spawnSync(
        process.execPath,
        [fileURLToPath(new URL("./stage.mjs", import.meta.url)), ...args],
        {
          cwd,
          env: { ...process.env, PK_CDN: env.PK_CDN },
          encoding: "utf8",
        },
      );
    },
    path: (name) => join(cwd, "cdn", name),
  };
}
test("Windows release needs no Mac artifacts", (t) => {
  const a = artifacts(t);
  a.add("windows-x86_64");
  const out = a.run();
  assert.equal(out.status, 0, out.stderr);
  const update = JSON.parse(readFileSync(a.path("latest.json")));
  assert.deepEqual(update.platforms, {
    "windows-x86_64": {
      signature: "signed",
      url: env.PK_CDN + "/releases/1.2.3/PK-Foto-windows-x86_64.exe",
    },
  });
  assert.ok(!existsSync(a.path("latest-macos.json")));
});
test("empty signature or missing requested platform blocks manifest generation", (t) => {
  const a = artifacts(t);
  a.add("windows-x86_64", " ");
  assert.notEqual(a.run().status, 0);
  a.add("windows-x86_64");
  assert.notEqual(a.run("--include-macos").status, 0);
  assert.ok(!existsSync(a.path("latest.json")));
});
test("macOS releases have an independent manifest", (t) => {
  const a = artifacts(t);
  for (const target of ["windows-x86_64", "darwin-aarch64", "darwin-x86_64"])
    a.add(target);
  const out = a.run("--include-macos");
  assert.equal(out.status, 0, out.stderr);
  const mac = JSON.parse(readFileSync(a.path("latest-macos.json")));
  assert.deepEqual(Object.keys(mac.platforms), [
    "darwin-aarch64",
    "darwin-x86_64",
  ]);
  assert.ok(existsSync(a.path("releases/1.2.3/PK-Foto-darwin-x86_64.dmg")));
});
test("platform model and large assets are hashed and staged per target", (t) => {
  const a = artifacts(t);
  for (const target of ["windows-x86_64", "darwin-aarch64", "darwin-x86_64"])
    a.add(target);
  const root = a.path("").slice(0, -4);
  mkdirSync(join(root, "assets/windows-x86_64/portrait"), { recursive: true });
  writeFileSync(
    join(root, "assets/windows-x86_64/portrait/retouch-dml.onnx"),
    "windows-directml-weights",
  );
  mkdirSync(join(root, "assets/darwin-aarch64/portrait"), { recursive: true });
  writeFileSync(
    join(root, "assets/darwin-aarch64/portrait/retouch-coreml.bin"),
    "mac-coreml-weights",
  );
  const out = a.run("--include-macos");
  assert.equal(out.status, 0, out.stderr);
  const winAssets = JSON.parse(readFileSync(a.path("assets-windows-x86_64.json")));
  assert.equal(winAssets.target, "windows-x86_64");
  assert.equal(winAssets.packs.length, 1);
  assert.equal(winAssets.packs[0].id, "portrait/retouch-dml.onnx");
  assert.match(winAssets.packs[0].sha256, /^[0-9a-f]{64}$/);
  assert.ok(existsSync(a.path("assets/" + winAssets.packs[0].sha256)));
  const macAssets = JSON.parse(readFileSync(a.path("assets-darwin-aarch64.json")));
  assert.equal(macAssets.packs[0].id, "portrait/retouch-coreml.bin");
  assert.ok(!existsSync(a.path("assets-darwin-x86_64.json")));
});
test("R2 publish plan verifies digests, excludes dev.json, sets Cache-Control and orders manifests last", (t) => {
  const a = artifacts(t);
  a.add("windows-x86_64");
  const root = a.path("").slice(0, -4);
  mkdirSync(join(root, "assets/windows-x86_64"), { recursive: true });
  writeFileSync(join(root, "assets/windows-x86_64/skin.onnx"), "weights-v1");
  const out = a.run();
  assert.equal(out.status, 0, out.stderr);

  const plan = buildPublishPlan(join(root, "cdn"), env.PK_CDN);
  assert.ok(!plan.some((item) => item.key === "dev.json"));
  const last = plan.at(-1);
  assert.equal(last.key, "latest.json");
  assert.equal(last.phase, 3);
  assert.match(last.cacheControl, /no-store/);
  const exe = plan.find((item) => item.key.endsWith(".exe"));
  assert.equal(exe.phase, 1);
  assert.match(exe.cacheControl, /immutable/);
  const assetManifest = plan.find((item) => item.key === "assets-windows-x86_64.json");
  assert.equal(assetManifest.phase, 2);
  assert.match(assetManifest.cacheControl, /no-store/);

  // Tampering with a content-addressed pack is rejected before publishing.
  const packItem = plan.find((item) => /^[0-9a-f]{64}\.json$/.test(item.key));
  writeFileSync(packItem.file, "tampered");
  assert.throws(() => buildPublishPlan(join(root, "cdn"), env.PK_CDN), /digest mismatch/i);
});
test("release preflight verifies version parity, production origins and signing requirements", () => {
  const repoRoot = fileURLToPath(new URL("..", import.meta.url));
  const ok = runReleasePreflight(
    repoRoot,
    {
      PK_CDN: "https://cdn.pkfoto.app",
      PK_LICENSE_URL: "https://license.pkfoto.app",
      PK_PUBLIC_KEY: "pubkey",
      TAURI_SIGNING_PRIVATE_KEY: "privkey",
    },
    { requireSigning: true },
  );
  assert.equal(ok.version, "0.1.0");
  assert.equal(ok.identifier, "app.pkfoto.desktop");
  assert.equal(ok.warnings.length, 1);

  // Rejects .invalid test origins when allowTestOrigins is false.
  assert.throws(
    () =>
      runReleasePreflight(repoRoot, env, {
        requireSigning: true,
        allowTestOrigins: false,
      }),
    /must not use a test\/local origin/,
  );

  // Rejects unconfirmed temporary identifier when --require-final-id is enforced.
  assert.throws(
    () =>
      runReleasePreflight(
        repoRoot,
        {
          PK_CDN: "https://cdn.pkfoto.app",
          PK_LICENSE_URL: "https://license.pkfoto.app",
        },
        { requireFinalIdentifier: true },
      ),
    /Temporary identifier/,
  );
});
