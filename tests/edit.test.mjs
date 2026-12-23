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
import {
  draw,
  drawAsync,
  computeHistogram,
  applySpatialBuffer,
} from "../web/edit.mjs";
import { createScheduler } from "../web/scheduler.mjs";
import { resumeDecision } from "../web/access.mjs";
import {
  normalizePreset,
  serializePresetBundle,
  parsePresetBundle,
} from "../web/presets.mjs";
test("Spatial portrait filters smooth skin noise, sharpen edges and blur outside mask", () => {
  // 20x20 patch: warm skin tone with slight alternating texture noise inside mask.
  const w = 20,
    h = 20;
  const skinBuf = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      const noise = (x + y) % 2 === 0 ? 12 : -12;
      skinBuf[i] = 200 + noise;
      skinBuf[i + 1] = 150 + noise;
      skinBuf[i + 2] = 120 + noise;
      skinBuf[i + 3] = 255;
    }
  }
  const smoothed = applySpatialBuffer(
    skinBuf.slice(),
    w,
    h,
    { ...defaults(), skinSmooth: 90 },
    { x: 0, y: 0, w: 1, h: 1 },
  );
  const centerA = (10 * w + 10) * 4;
  const centerB = (10 * w + 11) * 4;
  const rawDiff = Math.abs(skinBuf[centerA] - skinBuf[centerB]);
  const smoothDiff = Math.abs(smoothed[centerA] - smoothed[centerB]);
  assert.ok(smoothDiff < rawDiff);

  // Background blur preserves pixels well inside subject ellipse while softening outer background checkerboard.
  const bgBuf = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      const v = (x + y) % 2 === 0 ? 220 : 40;
      bgBuf[i] = bgBuf[i + 1] = bgBuf[i + 2] = v;
      bgBuf[i + 3] = 255;
    }
  }
  const blurred = applySpatialBuffer(
    bgBuf.slice(),
    w,
    h,
    { ...defaults(), bgBlur: 100 },
    { x: 0.35, y: 0.35, w: 0.3, h: 0.3 },
  );
  // Center pixel inside subject stays untouched.
  assert.equal(blurred[(10 * w + 10) * 4], bgBuf[(10 * w + 10) * 4]);
  // Corner background pixel is blended toward the local mean (~130).
  assert.ok(Math.abs(blurred[0] - 130) < Math.abs(bgBuf[0] - 130));
});

test("Skin retouch smooths YCbCr skin while preserving shading, color and non-skin edges", () => {
  const w = 32, h = 24;
  const input = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = (y * w + x) * 4;
    const base = x < 16 ? 176 : 205;
    const noise = (x + y) % 2 ? 9 : -9;
    input.set([base + noise, 136 + noise, 106 + noise, 255], i);
  }
  const out = applySpatialBuffer(input.slice(), w, h,
    { ...defaults(), skinSmooth: 100 }, { x: 0, y: 0, w: 1, h: 1 });
  const pixel = (x,y) => Array.from(out.slice((y*w+x)*4,(y*w+x)*4+3));
  assert.ok(Math.abs(pixel(8,12)[0]-pixel(9,12)[0]) < 18);
  assert.ok(Math.abs(pixel(8,12)[0]-pixel(24,12)[0]) > 15);
  assert.ok(pixel(8,12)[0] > pixel(8,12)[1] && pixel(8,12)[1] > pixel(8,12)[2]);
  assert.equal(out[3], 255);
});
test("Temperature, tint, shadows, highlights, vibrance and histogram behave predictably", () => {
  // Warm temperature boosts red and reduces blue while preserving alpha.
  const warm = adjust(
    new Uint8ClampedArray([120, 120, 120, 200]),
    { ...defaults(), temp: 60 },
    colors[0],
  );
  assert.ok(warm[0] > 120 && warm[2] < 120 && warm[3] === 200);

  // Shadows lift dark tones more strongly than bright tones; highlights pull bright tones cleanly.
  const dark = adjust(
    new Uint8ClampedArray([30, 30, 30, 255]),
    { ...defaults(), shadows: 80 },
    colors[0],
  );
  assert.ok(dark[0] > 50);
  const bright = adjust(
    new Uint8ClampedArray([230, 230, 230, 255]),
    { ...defaults(), highlights: -80 },
    colors[0],
  );
  assert.ok(bright[0] < 205);

  // Skin-protective vibrance boosts saturated blues more gently on skin tones (R > G > B).
  const skin = adjust(
    new Uint8ClampedArray([190, 145, 115, 255]),
    { ...defaults(), vibrance: 80 },
    colors[0],
  );
  const sky = adjust(
    new Uint8ClampedArray([115, 145, 190, 255]),
    { ...defaults(), vibrance: 80 },
    colors[0],
  );
  const skinSpread = skin[0] - skin[2] - (190 - 115);
  const skySpread = sky[2] - sky[0] - (190 - 115);
  assert.ok(skySpread > skinSpread && skinSpread > 0);

  // Histogram counts non-transparent pixels accurately across bins.
  const hist = computeHistogram(
    new Uint8ClampedArray([0, 0, 0, 255, 255, 255, 255, 255, 128, 128, 128, 0]),
    64,
  );
  assert.equal(hist.luma[0], 1);
  assert.equal(hist.luma[63], 1);
  assert.equal(hist.max, 1);
});
test("Presets normalize legacy aliases, clamp ranges and roundtrip JSON bundles", () => {
  const legacy = normalizePreset({
    name: "Studio Warm",
    exposure: 18,
    saturation: -12,
    temperature: 25,
    highlight: -40,
    shadow: 150,
    look: 99,
  });
  assert.equal(legacy.name, "Studio Warm");
  assert.equal(legacy.light, 18);
  assert.equal(legacy.sat, -12);
  assert.equal(legacy.temp, 25);
  assert.equal(legacy.highlights, -40);
  assert.equal(legacy.shadows, 100);
  assert.equal(legacy.look, 0);

  const json = serializePresetBundle([legacy]);
  const parsed = parsePresetBundle(json);
  assert.equal(parsed.length, 1);
  assert.deepEqual(parsed[0], legacy);
  assert.throws(() => parsePresetBundle("not-json"));
});
test("Resume policy avoids interrupting active edits while catching expired leases after sleep", () => {
  assert.equal(
    resumeDecision({
      dialogOpen: true,
      initialized: true,
      nowMs: 50_000,
      leaseEndMs: 100_000,
      lastCheckedMs: 0,
    }),
    "ignore",
  );
  // Rapid Alt-Tab within 15s throttle does not spam checks or flash a modal.
  assert.equal(
    resumeDecision({
      dialogOpen: false,
      initialized: true,
      nowMs: 10_000,
      leaseEndMs: 100_000,
      lastCheckedMs: 5_000,
    }),
    "ignore",
  );
  // Returning after 15s renews silently without locking the editor.
  assert.equal(
    resumeDecision({
      dialogOpen: false,
      initialized: true,
      nowMs: 30_000,
      leaseEndMs: 100_000,
      lastCheckedMs: 5_000,
    }),
    "renew",
  );
  // Waking from sleep past lease expiry immediately flags expiration.
  assert.equal(
    resumeDecision({
      dialogOpen: false,
      initialized: true,
      nowMs: 120_000,
      leaseEndMs: 100_000,
      lastCheckedMs: 5_000,
    }),
    "expired",
  );
});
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

import {
  hasNativeRetouch,
  needsAiMatting,
  needsAiParsing,
} from "../web/edit.mjs";

test("Studio color filters and LK Magic retouch helpers behave predictably", () => {
  const sample = new Uint8ClampedArray([180, 140, 110, 255]);
  assert.deepEqual(
    adjust(sample.slice(), { ...defaults(), filter: "none" }, colors[0]),
    sample,
  );
  for (const id of ["oxygen", "porcelain", "soft", "film", "vintage", "cinematic"]) {
    const out = adjust(sample.slice(), { ...defaults(), filter: id }, colors[0]);
    assert.equal(out[3], 255);
    assert.ok(
      out[0] !== sample[0] || out[1] !== sample[1] || out[2] !== sample[2],
      `filter ${id} should transform RGB`,
    );
  }

  assert.equal(hasNativeRetouch(defaults()), false);
  assert.equal(hasNativeRetouch({ ...defaults(), blemish: 55 }), true);
  assert.equal(hasNativeRetouch({ ...defaults(), bgMode: "blue" }), true);
  assert.equal(hasNativeRetouch({ ...defaults(), liquify: [{ x0: 0.4, y0: 0.4, x1: 0.45, y1: 0.4, radius: 0.08, strength: 0.5 }] }), true);
  assert.equal(needsAiMatting(defaults()), false);
  assert.equal(needsAiMatting({ ...defaults(), bgBlur: 40 }), true);
  assert.equal(needsAiMatting({ ...defaults(), bgMode: "white" }), true);
  assert.equal(needsAiParsing(defaults()), false);
  assert.equal(needsAiParsing({ ...defaults(), teethWhiten: 60 }), true);
  assert.equal(needsAiParsing({ ...defaults(), clothSmooth: 50 }), true);

  const extended = normalizePreset({
    name: "Studio Bridal",
    filter: "porcelain",
    blemish: 70,
    faceSlim: 140,
    chinLength: -120,
    teethWhiten: 50,
    lipIntensity: 40,
    lipColor: "coral",
    clothSmooth: 60,
    bgMode: "gray",
    bgClean: 45,
  });
  assert.equal(extended.filter, "porcelain");
  assert.equal(extended.blemish, 70);
  assert.equal(extended.faceSlim, 100);
  assert.equal(extended.chinLength, -100);
  assert.equal(extended.lipColor, "coral");
  assert.equal(extended.bgMode, "gray");
  assert.equal(extended.clothSmooth, 60);
  const roundtrip = parsePresetBundle(serializePresetBundle([extended]));
  assert.deepEqual(roundtrip[0], extended);
});
