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
import { draw, drawAsync } from "../web/edit.mjs";
import { createScheduler } from "../web/scheduler.mjs";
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
test("Scheduler coalesces rapid slider previews, discards stale photos and yields background export", async () => {
  const queuedFrames = new Map();
  let nextFrame = 1;
  let clock = 100;
  const scheduler = createScheduler({
    scheduleFrame: (cb) => {
      const id = nextFrame++;
      queuedFrames.set(id, cb);
      return id;
    },
    cancelFrame: (id) => queuedFrames.delete(id),
    yieldTick: () => Promise.resolve(),
    now: () => clock,
    sliceBudgetMs: 10,
  });

  // Rapid slider updates coalesce so only the latest revision renders.
  const rendered = [];
  const r1 = scheduler.nextEditRevision();
  scheduler.schedulePreview(r1, (rev) => rendered.push(rev));
  const r2 = scheduler.nextEditRevision();
  scheduler.schedulePreview(r2, (rev) => rendered.push(rev));
  const r3 = scheduler.nextEditRevision();
  scheduler.schedulePreview(r3, (rev) => rendered.push(rev));
  assert.equal(queuedFrames.size, 1);
  assert.equal(scheduler.shouldYield(), true);
  for (const cb of [...queuedFrames.values()]) cb();
  assert.deepEqual(rendered, [r3]);

  // Rapid photo switches invalidate stale loads and make background export wait until idle.
  const firstPhoto = scheduler.nextPhotoRevision();
  const secondPhoto = scheduler.nextPhotoRevision();
  assert.equal(scheduler.isCurrentPhoto(firstPhoto.photoRevision), false);
  assert.equal(scheduler.isCurrentPhoto(secondPhoto.photoRevision), true);

  const release = scheduler.beginInteractive();
  let resumed = false;
  const waiting = scheduler.yieldToInteractive().then(() => {
    resumed = true;
  });
  await Promise.resolve();
  assert.equal(resumed, false);
  release();
  await waiting;
  assert.equal(resumed, true);

  // After interactive activity cools down, background export yields only when a slice exceeds budget.
  clock += 50;
  assert.equal(scheduler.shouldYield(clock), false);
  assert.equal(scheduler.shouldYield(clock - 15), true);
});
test("Cooperative drawAsync matches synchronous draw byte-for-byte and yields between strips", async () => {
  function mockCanvas(sourcePixels, width, height) {
    let buffer = new Uint8ClampedArray(width * height * 4);
    return {
      width: 0,
      height: 0,
      pixels: () => buffer,
      getContext() {
        return {
          fillStyle: "",
          fillRect() {},
          drawImage() {
            buffer = sourcePixels.slice();
          },
          getImageData(_x, y, w, h) {
            const start = y * w * 4;
            return {
              data: buffer.slice(start, start + w * h * 4),
              width: w,
              height: h,
            };
          },
          putImageData(imgData, _x, y) {
            buffer.set(imgData.data, y * imgData.width * 4);
          },
        };
      },
    };
  }

  // Use dimensions that span multiple 4 MiB strips (width=2048 -> 512 rows/strip, height=1100 -> 3 strips).
  const width = 2048,
    height = 1100;
  const source = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < source.length; i += 4) {
    source[i] = (i >> 2) & 255;
    source[i + 1] = (i >> 6) & 255;
    source[i + 2] = (i >> 10) & 255;
    source[i + 3] = 255;
  }
  const img = { naturalWidth: width, naturalHeight: height };
  const settings = {
    ...defaults(),
    look: 1,
    light: 12,
    contrast: 8,
    sat: 15,
    mask: { x: 0.1, y: 0.1, w: 0.8, h: 0.8 },
  };
  const syncCanvas = mockCanvas(source, width, height);
  const asyncCanvas = mockCanvas(source, width, height);

  draw(syncCanvas, img, settings, colors, Infinity, false);
  let yields = 0;
  const completed = await drawAsync(asyncCanvas, img, settings, colors, {
    max: Infinity,
    opaque: false,
    shouldYield: () => true,
    yieldNow: async () => {
      yields += 1;
    },
  });
  assert.equal(completed, true);
  assert.equal(yields, 2);
  assert.deepEqual(asyncCanvas.pixels(), syncCanvas.pixels());

  // Cancellation aborts before finishing.
  const cancelledCanvas = mockCanvas(source, width, height);
  let checks = 0;
  const cancelled = await drawAsync(cancelledCanvas, img, settings, colors, {
    shouldCancel: () => ++checks > 2,
  });
  assert.equal(cancelled, false);
});
