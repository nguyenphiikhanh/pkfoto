import { createHash } from "node:crypto";
import {
  globSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { relative } from "node:path";
import { digest } from "./pack.mjs";
import { httpsOrigin } from "./installer.mjs";

const { version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json"));
const cdn = httpsOrigin(process.env.PK_CDN, "PK_CDN");
const includeMac = process.argv.includes("--include-macos");
const release = "releases/" + version + "/";
const copies = [];
const assetManifests = {};

function stagePlatformAssets(target) {
  const dir = "assets/" + target;
  if (!existsSync(dir)) return;
  const files = globSync(dir + "/**/*")
    .filter((f) => statSync(f).isFile())
    .sort();
  if (!files.length) return;
  const packs = [];
  for (const file of files) {
    const data = readFileSync(file);
    if (!data.length) throw new Error("Empty platform asset: " + file);
    const sha256 = createHash("sha256").update(data).digest("hex");
    const rel = relative(dir, file).replaceAll("\\", "/");
    const dest = "assets/" + sha256;
    copies.push([file, dest]);
    packs.push({
      id: rel,
      sha256,
      bytes: data.length,
      url: cdn + "/" + dest,
    });
  }
  assetManifests["assets-" + target + ".json"] = { version, target, packs };
}

function bundle(target) {
  const mac = target.startsWith("darwin-");
  const suffix = mac ? ".app.tar.gz" : ".exe";
  const dir = "artifacts/" + target;
  const files = globSync(dir + "/**/*" + suffix + ".sig");
  if (files.length !== 1)
    throw new Error("Expected one signed bundle for " + target);
  const signature = readFileSync(files[0], "utf8").trim();
  if (!signature) throw new Error("Empty updater signature for " + target);
  const name = release + "PK-Foto-" + target;
  copies.push([files[0].slice(0, -4), name + suffix]);
  if (mac) {
    const dmg = globSync(dir + "/**/*.dmg");
    if (dmg.length !== 1) throw new Error("Expected one DMG for " + target);
    copies.push([dmg[0], name + ".dmg"]);
  }
  stagePlatformAssets(target);
  return { signature, url: cdn + "/" + name + suffix };
}

// Validate the entire requested set before emitting update manifests.
const manifests = {
  "latest.json": { "windows-x86_64": bundle("windows-x86_64") },
};
if (includeMac) {
  manifests["latest-macos.json"] = {
    "darwin-aarch64": bundle("darwin-aarch64"),
    "darwin-x86_64": bundle("darwin-x86_64"),
  };
}
for (const [source] of copies) {
  if (!statSync(source).size) throw new Error("Empty artifact: " + source);
}
mkdirSync("cdn/" + release, { recursive: true });
if (Object.keys(assetManifests).length) {
  mkdirSync("cdn/assets", { recursive: true });
}
for (const [source, name] of copies) {
  copyFileSync(source, "cdn/" + name);
  console.log(name, statSync(source).size, "bytes");
}
for (const [name, payload] of Object.entries(assetManifests)) {
  writeFileSync("cdn/" + name, JSON.stringify(payload, null, 2));
}
for (const [name, platforms] of Object.entries(manifests)) {
  writeFileSync("cdn/" + name, JSON.stringify({ version, platforms }, null, 2));
}
console.log(
  "Publish " +
    digest +
    ".json and " +
    release +
    (Object.keys(assetManifests).length
      ? " and assets/ (" + Object.keys(assetManifests).join(", ") + ")"
      : "") +
    " before " +
    Object.keys(manifests).join(", "),
);
