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
