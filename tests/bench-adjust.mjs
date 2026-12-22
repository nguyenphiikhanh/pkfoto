// Compare against PK-Foto 0.1.0 on the same host. This measures only pixel transforms.
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { adjust } from "../web/edit.mjs";
import { pack } from "../scripts/pack.mjs";
const previous = execFileSync("git", ["show", "ff26e12:web/edit.mjs"]);
const before = await import(
  "data:text/javascript;base64," + previous.toString("base64")
);
const lut = JSON.parse(pack)[1];
const data = new Uint8ClampedArray(6000 * 4000 * 4);
for (let i = 0; i < data.length; i += 4) {
  data[i] = (i >> 2) & 255;
  data[i + 1] = (i >> 10) & 255;
  data[i + 2] = (i >> 18) & 255;
  data[i + 3] = 255;
}
const frame = data.slice();
for (const sat of [0, 30]) {
  const s = { look: 1, light: 15, contrast: 12, sat };
  const reference = before.adjust(data.slice(), s, lut);
  frame.set(data);
  const variant = adjust(frame, s, lut);
  assert.ok(
    Buffer.compare(
      Buffer.from(reference.buffer),
      Buffer.from(variant.buffer),
    ) === 0,
    "Result changed",
  );
  const times = [[], []];
  for (let trial = 0; trial < 9; trial++) {
    for (const i of [trial % 2, 1 - (trial % 2)]) {
      frame.set(data);
      const fn = [before.adjust, adjust][i];
      const start = performance.now();
      fn(frame, s, lut);
      if (trial >= 2) times[i].push(performance.now() - start);
    }
  }
  const [oldMS, newMS] = times.map((r) =>
    r.sort((a, b) => a - b)[3].toFixed(2),
  );
  console.log({ sat, oldMS, newMS });
}
