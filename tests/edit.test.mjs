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
import {
  region,
  projection,
  transform,
  processRows,
  mutate,
  move,
} from "../web/edit.mjs";
test("Reversed drags and nested crop use original coordinates", () => {
  const area = region(
    { x: 1, y: 0.75 },
    { x: 0.5, y: 0 },
    { x: 0.25, y: 0, w: 0.5, h: 1 },
  );
  assert.deepEqual(area, { x: 0.5, y: 0, w: 0.25, h: 0.75 });
  assert.deepEqual(projection(area, area), { x: 0, y: 0, w: 1, h: 1 });
});
test("A mask uses the same rows across strips, including alpha", () => {
  const bytes = new Uint8ClampedArray(4 * 5 * 5).fill(50);
  const apply = transform({ ...defaults(), light: 50 }, colors[0]);
  const area = { x: 0, y: 0, w: 1, h: 1 };
  processRows(bytes.subarray(0, 40), apply, 5, 5, area, 0);
  processRows(bytes.subarray(40), apply, 5, 5, area, 2);
  assert.deepEqual(Array.from(bytes.slice(0, 4)), [50, 50, 50, 50]);
  assert.deepEqual(Array.from(bytes.slice(48, 52)), [100, 100, 100, 50]);
  assert.equal(bytes[88], 100);
  assert.equal(bytes[96], 50);
});
test("Undo coalesces a slider drag and clears redo on a new edit", () => {
  const p = { settings: defaults(), undo: [], redo: [] };
  mutate(p, { ...p.settings, light: 12 });
  mutate(p, { ...p.settings, light: 23 }, true);
  move(p, "undo");
  assert.equal(p.settings.light, 0);
  move(p, "redo");
  assert.equal(p.settings.light, 23);
  move(p, "undo");
  mutate(p, { ...p.settings, sat: 90 });
  assert.equal(p.redo.length, 0);
});
import { profile, matchCurve } from "../web/references.mjs";
test("Profiles ignore transparency, keep neutral masters and shift toward a warm reference", () => {
  const source = profile([128, 128, 128, 255, 255, 255, 255, 0]);
  assert.deepEqual(source, [
    [128, 0],
    [128, 0],
    [128, 0],
  ]);
  const neutral = matchCurve({ source, target: source });
  assert.equal(neutral[0][177], 177);
  const target = profile([180, 120, 80, 255]);
  const match = matchCurve({ source, target });
  assert.ok(match[0][128] > 128);
  assert.ok(match[2][128] < 128);
  assert.equal(match[0][255], 255);
  assert.equal(match[2][0], 0);
});
