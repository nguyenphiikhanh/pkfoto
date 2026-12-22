// Measure interactive preview median/p95 latency and cooperative 24 MP export slice times.
import { defaults, draw, drawAsync } from "../web/edit.mjs";
import { createScheduler } from "../web/scheduler.mjs";
import { pack } from "../scripts/pack.mjs";

const luts = JSON.parse(pack);

function makeCanvas(sourcePixels, width, height) {
  let buf = new Uint8ClampedArray(width * height * 4);
  return {
    width: 0,
    height: 0,
    getContext() {
      return {
        fillStyle: "",
        fillRect() {},
        drawImage() {
          buf = sourcePixels.slice();
        },
        getImageData(_x, y, w, h) {
          const start = y * w * 4;
          return { data: buf.slice(start, start + w * h * 4), width: w, height: h };
        },
        putImageData(imgData, _x, y) {
          buf.set(imgData.data, y * imgData.width * 4);
        },
      };
    },
  };
}

function percentile(values, p) {
  const sorted = values.toSorted((a, b) => a - b);
  const idx = Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1);
  return Number(sorted[idx].toFixed(2));
}

function syntheticPixels(w, h) {
  const data = new Uint8ClampedArray(w * h * 4);
  for (let i = 0; i < data.length; i += 4) {
    data[i] = (i >> 2) & 255;
    data[i + 1] = (i >> 10) & 255;
    data[i + 2] = (i >> 18) & 255;
    data[i + 3] = 255;
  }
  return data;
}

// 1. Interactive preview render latency at 1500x1000 across rapid slider edits.
const previewW = 1500,
  previewH = 1000;
const previewSrc = syntheticPixels(previewW, previewH);
const previewCanvas = makeCanvas(previewSrc, previewW, previewH);
const previewImg = { naturalWidth: previewW, naturalHeight: previewH };

const previewTimes = [];
for (let i = 0; i < 22; i++) {
  const s = { ...defaults(), look: 1, light: -20 + i * 2, contrast: 10, sat: 0 };
  const t0 = performance.now();
  draw(previewCanvas, previewImg, s, luts, 1500, true);
  const elapsed = performance.now() - t0;
  if (i >= 2) previewTimes.push(elapsed);
}

// 2. Cooperative 24 MP export strip yield cadence while interactive previews arrive.
const exportW = 6000,
  exportH = 4000;
const exportSrc = syntheticPixels(exportW, exportH);
const exportCanvas = makeCanvas(exportSrc, exportW, exportH);
const exportImg = { naturalWidth: exportW, naturalHeight: exportH };
const scheduler = createScheduler({
  scheduleFrame: (cb) => {
    queueMicrotask(cb);
    return 1;
  },
  cancelFrame: () => {},
  yieldTick: () => Promise.resolve(),
  sliceBudgetMs: 12,
});

const sliceTimes = [];
let yields = 0;
let lastStripEnd = performance.now();
const exportStart = lastStripEnd;
await drawAsync(
  exportCanvas,
  exportImg,
  { ...defaults(), look: 1, light: 12, contrast: 8, sat: 0 },
  luts,
  {
    max: Infinity,
    opaque: true,
    shouldYield(sliceStart) {
      const elapsed = performance.now() - sliceStart;
      sliceTimes.push(elapsed);
      return scheduler.shouldYield(sliceStart) || elapsed >= 12;
    },
    async yieldNow() {
      yields += 1;
      // Simulate an interactive slider preview preempting between export strips.
      if (yields <= 5) {
        const release = scheduler.beginInteractive();
        draw(
          previewCanvas,
          previewImg,
          { ...defaults(), look: 2, light: yields * 5, contrast: 4, sat: 0 },
          luts,
          1500,
          true,
        );
        release();
      }
      await scheduler.yieldToInteractive();
    },
  },
);
const exportTotalMs = Number((performance.now() - exportStart).toFixed(2));

console.log({
  preview1500x1000Ms: {
    median: percentile(previewTimes, 50),
    p95: percentile(previewTimes, 95),
    samples: previewTimes.length,
  },
  export24MpCooperative: {
    totalMs: exportTotalMs,
    yields,
    sliceMedianMs: sliceTimes.length ? percentile(sliceTimes, 50) : 0,
    sliceP95Ms: sliceTimes.length ? percentile(sliceTimes, 95) : 0,
  },
});
