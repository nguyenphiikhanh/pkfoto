import { createHash } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
export const pack = JSON.stringify(
  [
    [1, 1, 1],
    [1.08, 1.01, 0.93],
    [0.93, 1.02, 1.09],
    [1.08, 0.98, 0.96],
  ].map((rgb) =>
    rgb.map((gain) =>
      Array.from({ length: 256 }, (_, i) =>
        Math.min(255, Math.round(i * gain)),
      ),
    ),
  ),
);
export const digest = createHash("sha256").update(pack).digest("hex");
mkdirSync("cdn", { recursive: true });
writeFileSync("cdn/" + digest + ".json", pack);
console.log("cdn/" + digest + ".json");
writeFileSync("cdn/dev.json", pack);
