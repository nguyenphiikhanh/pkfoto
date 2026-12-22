import test from "node:test";
import assert from "node:assert/strict";
import { en, vi } from "../web/text.mjs";
import { adjust, defaults } from "../web/edit.mjs";
import { pack } from "../scripts/pack.mjs";
const colors = JSON.parse(pack);
test("Locale keys match", () =>
  assert.deepEqual(Object.keys(en).sort(), Object.keys(vi).sort()));
test("Neutral profile preserves every channel", () => {
  const bytes = Uint8ClampedArray.from({ length: 1024 }, (_, i) =>
    Math.floor(i / 4),
  );
  assert.deepEqual(adjust(bytes.slice(), defaults(), colors[0]), bytes);
});
test("Exposure clips highlights and preserves alpha", () => {
  assert.deepEqual(
    [
      ...adjust(
        new Uint8ClampedArray([200, 100, 0, 63]),
        { ...defaults(), light: 50 },
        colors[0],
      ),
    ],
    [255, 200, 0, 63],
  );
});
test("Desaturation yields neutral gray", () => {
  const [r, g, b] = adjust(
    new Uint8ClampedArray([255, 0, 0, 255]),
    { ...defaults(), sat: -100 },
    colors[0],
  );
  assert.equal(r, g);
  assert.equal(g, b);
});
