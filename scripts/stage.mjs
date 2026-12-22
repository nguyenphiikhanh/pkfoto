import {
  globSync,
  copyFileSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { digest } from "./pack.mjs";
const { version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json"));
const cdn = process.env.PK_CDN;
const platforms = {};
for (const target of ["windows-x86_64", "darwin-aarch64", "darwin-x86_64"]) {
  const suffix = target.startsWith("windows") ? ".exe" : ".app.tar.gz";
  const dir = "artifacts/" + target;
  const files = globSync(dir + "/**/*" + suffix + ".sig");
  if (files.length !== 1)
    throw Error("Expected one signed bundle for " + target);
  const name = "releases/" + version + "/PK-Foto-" + target + suffix;
  mkdirSync("cdn/releases/" + version, { recursive: true });
  copyFileSync(files[0].slice(0, -4), "cdn/" + name);
  platforms[target] = {
    signature: readFileSync(files[0], "utf8").trim(),
    url: cdn + "/" + name,
  };
  if (suffix !== ".exe") {
    const dmg = globSync(dir + "/**/*.dmg");
    if (dmg.length !== 1) throw Error("Missing DMG");
    copyFileSync(
      dmg[0],
      "cdn/releases/" + version + "/PK-Foto-" + target + ".dmg",
    );
  }
}
if (!/^https:\/\/[\w.-]+$/.test(cdn)) throw Error("Set PK_CDN");
writeFileSync(
  "cdn/latest.json",
  JSON.stringify({ version, platforms }, null, 2),
);
console.log(
  "Publish " + digest + ".json and releases/" + version + " before latest.json",
);
