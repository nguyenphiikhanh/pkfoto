import { gpuRetouch } from "./retouch.mjs";
import { matchCurve } from "./references.mjs";

export const defaults = () => ({
  look: 0,
  filter: "none",
  matching: null,
  light: 0,
  contrast: 0,
  sat: 0,
  temp: 0,
  tint: 0,
  highlights: 0,
  shadows: 0,
  vibrance: 0,
  vignette: 0,
  blemish: 0,
  skinSmooth: 0,
  skinWhiten: 0,
  darkCircles: 0,
  contour3d: 0,
  sharpen: 0,
  faceSlim: 0,
  chinLength: 0,
  eyeEnlarge: 0,
  noseSlim: 0,
  mouthSmile: 0,
  forehead: 0,
  teethWhiten: 0,
  eyeBrighten: 0,
  lipIntensity: 0,
  lipColor: "rose",
  blush: 0,
  browEnhance: 0,
  hairPolish: 0,
  clothSmooth: 0,
  bgBlur: 0,
  bgClean: 0,
  bgMode: "original",
  liquify: [],
  crop: null,
  mask: null,
});
export const full = { x: 0, y: 0, w: 1, h: 1 };

// Studio LUTs inspired by LK Magic color filters (additive to the 4 base R2 LUTs).
const STUDIO_FILTERS = {
  oxygen: [
    [0.98, 1.03, 1.06],
    [4, 8, 12],
    1.04,
  ],
  porcelain: [
    [1.04, 1.03, 1.05],
    [10, 9, 12],
    0.96,
  ],
  soft: [
    [1.03, 1.01, 0.99],
    [8, 6, 8],
    0.92,
  ],
  film: [
    [1.04, 1.02, 0.94],
    [6, 4, 10],
    1.08,
  ],
  vintage: [
    [1.07, 1.0, 0.88],
    [10, 6, 12],
    0.95,
  ],
  cinematic: [
    [1.06, 0.99, 1.03],
    [-4, -2, 8],
    1.12,
  ],
};

function composeStudioFilter(baseLut, filterName) {
  const spec = STUDIO_FILTERS[filterName];
  if (!spec) return baseLut;
  const [gains, lifts, contrast] = spec;
  return baseLut.map((channel, c) =>
    Uint8Array.from({ length: 256 }, (_, v) => {
      const x = channel[v];
      const y = (x - 128) * contrast + 128;
      return Math.max(0, Math.min(255, Math.round(y * gains[c] + lifts[c])));
    }),
  );
}

// Both regions use uncropped image coordinates, so repeated crops stay non-destructive.
export function region(start, end, crop = full) {
  const x = Math.min(start.x, end.x),
    y = Math.min(start.y, end.y);
  return {
    x: crop.x + x * crop.w,
    y: crop.y + y * crop.h,
    w: Math.abs(end.x - start.x) * crop.w,
    h: Math.abs(end.y - start.y) * crop.h,
  };
}

export function projection(area, viewport) {
  return {
    x: (area.x - viewport.x) / viewport.w,
    y: (area.y - viewport.y) / viewport.h,
    w: area.w / viewport.w,
    h: area.h / viewport.h,
  };
}

export function mutate(photo, next, coalesce = false) {
  if (!coalesce) {
    photo.undo.push(photo.settings);
    if (photo.undo.length > 40) photo.undo.shift();
  }
  photo.settings = next;
  photo.redo = [];
}

export function move(photo, direction) {
  const to = direction === "undo" ? "redo" : "undo";
  if (!photo[direction].length) return;
  photo[to].push(photo.settings);
  photo.settings = photo[direction].pop();
}

export function hasAdjustments(settings) {
  return Boolean(
    settings.matching ||
      settings.look ||
      (settings.filter && settings.filter !== "none") ||
      settings.light ||
      settings.contrast ||
      settings.sat ||
      settings.temp ||
      settings.tint ||
      settings.highlights ||
      settings.shadows ||
      settings.vibrance,
  );
}

export function hasSpatialEffects(settings) {
  return Boolean(settings.skinSmooth || settings.sharpen || settings.bgBlur);
}

// Returns true when any LK Magic Rust AI retouch feature is active.
export function hasNativeRetouch(settings) {
  return Boolean(
    settings.blemish ||
      settings.skinWhiten ||
      settings.darkCircles ||
      settings.contour3d ||
      settings.faceSlim ||
      settings.chinLength ||
      settings.eyeEnlarge ||
      settings.noseSlim ||
      settings.mouthSmile ||
      settings.forehead ||
      settings.teethWhiten ||
      settings.eyeBrighten ||
      settings.lipIntensity ||
      settings.blush ||
      settings.browEnhance ||
      settings.hairPolish ||
      settings.clothSmooth ||
      settings.bgClean ||
      (settings.bgMode && settings.bgMode !== "original") ||
      settings.vignette ||
      (Array.isArray(settings.liquify) && settings.liquify.length > 0),
  );
}

export function needsAiMatting(settings) {
  return Boolean(
    settings.bgBlur ||
      settings.bgClean ||
      settings.clothSmooth ||
      (settings.bgMode && settings.bgMode !== "original"),
  );
}

export function needsAiParsing(settings) {
  return Boolean(
    settings.blemish ||
      settings.skinSmooth ||
      settings.skinWhiten ||
      settings.darkCircles ||
      settings.contour3d ||
      settings.faceSlim ||
      settings.chinLength ||
      settings.eyeEnlarge ||
      settings.noseSlim ||
      settings.mouthSmile ||
      settings.forehead ||
      settings.teethWhiten ||
      settings.eyeBrighten ||
      settings.lipIntensity ||
      settings.blush ||
      settings.browEnhance ||
      settings.hairPolish ||
      settings.clothSmooth,
  );
}

// Combine channel transforms once per render. No temporary full-size frame is needed.
export function transform(settings, lut) {
  const effectiveLut = composeStudioFilter(lut, settings.filter);
  const light = settings.light || 0;
  const contrastVal = settings.contrast || 0;
  const satVal = settings.sat || 0;
  const temp = settings.temp || 0;
  const tint = settings.tint || 0;
  const highlights = settings.highlights || 0;
  const shadows = settings.shadows || 0;
  const vibrance = settings.vibrance || 0;

  const exp = 2 ** (light / 50);
  const contrast = 1 + contrastVal / 100;
  const sat = 1 + satVal / 100;
  const index = (v) =>
    Math.max(0, Math.min(255, Math.round((v * exp - 128) * contrast + 128)));

  const rGain = 1 + temp * 0.0025 + tint * 0.0012;
  const gGain = 1 - tint * 0.0022;
  const bGain = 1 - temp * 0.0025 + tint * 0.0012;

  // Fast channel-LUT path whenever only independent per-channel adjustments are active.
  if (satVal === 0 && highlights === 0 && shadows === 0 && vibrance === 0) {
    const gains = [rGain, gGain, bGain];
    const [r, g, b] = effectiveLut.map((channel, c) =>
      Uint8Array.from({ length: 256 }, (_, v) =>
        channel[index(gains[c] === 1 ? v : v * gains[c])],
      ),
    );
    return (data, start, end) => {
      for (let i = start; i < end; i += 4) {
        data[i] = r[data[i]];
        data[i + 1] = g[data[i + 1]];
        data[i + 2] = b[data[i + 2]];
      }
    };
  }

  const [red, green, blue] = effectiveLut;
  // Exact fast saturation path when no white-balance, tone recovery or vibrance is active.
  if (temp === 0 && tint === 0 && highlights === 0 && shadows === 0 && vibrance === 0) {
    return (data, start, end) => {
      for (let i = start; i < end; i += 4) {
        const r = data[i],
          g = data[i + 1],
          b = data[i + 2];
        const gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        data[i] = red[index(gray + (r - gray) * sat)];
        data[i + 1] = green[index(gray + (g - gray) * sat)];
        data[i + 2] = blue[index(gray + (b - gray) * sat)];
      }
    };
  }

  const shadowScale = shadows * 0.55;
  const highlightScale = highlights * 0.55;
  const vibAmount = vibrance / 100;

  return (data, start, end) => {
    for (let i = start; i < end; i += 4) {
      let r = data[i] * rGain;
      let g = data[i + 1] * gGain;
      let b = data[i + 2] * bGain;
      let gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
      if (shadowScale !== 0 || highlightScale !== 0) {
        const luma = Math.max(0, Math.min(1, gray / 255));
        const delta =
          shadowScale * (1 - luma) * (1 - luma) + highlightScale * luma * luma;
        r += delta;
        g += delta;
        b += delta;
        gray += delta;
      }
      let satFactor = sat;
      if (vibAmount !== 0) {
        const maxC = Math.max(r, g, b);
        const minC = Math.min(r, g, b);
        const currentSat = maxC > 1 ? (maxC - minC) / maxC : 0;
        // Gently protect portrait skin hues (R > G > B) from over-saturation.
        const skinWeight = r > g && g > b ? 0.55 : 1;
        satFactor *= 1 + vibAmount * (1 - currentSat) * skinWeight;
      }
      data[i] = red[index(gray + (r - gray) * satFactor)];
      data[i + 1] = green[index(gray + (g - gray) * satFactor)];
      data[i + 2] = blue[index(gray + (b - gray) * satFactor)];
    }
  };
}

// Each masked scanline contributes a single horizontal span inside the ellipse.
export function processRows(
  data,
  apply,
  width,
  height,
  mask,
  offset = 0,
  minX = 0,
) {
  if (!mask && minX <= 0) {
    apply(data, 0, data.length);
    return data;
  }
  if (!mask) {
    const startCol = Math.min(width, Math.max(0, minX));
    for (let i = 0; i < data.length; i += width * 4) {
      if (startCol < width) apply(data, i + startCol * 4, i + width * 4);
    }
    return data;
  }
  const rx = (mask.w * width) / 2,
    ry = (mask.h * height) / 2;
  const cx = mask.x * width + rx,
    cy = mask.y * height + ry;
  for (let i = 0, row = 0; i < data.length; i += width * 4, row++) {
    const dy = (offset + row + 0.5 - cy) / ry;
    if (Math.abs(dy) > 1) continue;
    const dx = rx * Math.sqrt(1 - dy * dy);
    const x0 = Math.max(minX, Math.ceil(cx - dx - 0.5));
    const x1 = Math.min(width, Math.floor(cx + dx - 0.5) + 1);
    if (x0 < x1) apply(data, i + x0 * 4, i + x1 * 4);
  }
  return data;
}

export function adjust(data, settings, lut) {
  return processRows(data, transform(settings, lut));
}

// Compute a compact RGB and luminance histogram from RGBA bytes, skipping transparent pixels.
export function computeHistogram(data, bins = 64, stridePixels = 1) {
  const r = new Uint32Array(bins);
  const g = new Uint32Array(bins);
  const b = new Uint32Array(bins);
  const luma = new Uint32Array(bins);
  const scale = bins / 256;
  const step = Math.max(1, stridePixels) * 4;
  let max = 0;
  for (let i = 0; i < data.length; i += step) {
    if (data[i + 3] === 0) continue;
    const rb = Math.min(bins - 1, (data[i] * scale) | 0);
    const gb = Math.min(bins - 1, (data[i + 1] * scale) | 0);
    const bb = Math.min(bins - 1, (data[i + 2] * scale) | 0);
    const lb = Math.min(
      bins - 1,
      ((0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) *
        scale) |
        0,
    );
    const rv = ++r[rb];
    const gv = ++g[gb];
    const bv = ++b[bb];
    const lv = ++luma[lb];
    if (rv > max) max = rv;
    if (gv > max) max = gv;
    if (bv > max) max = bv;
    if (lv > max) max = lv;
  }
  return { r, g, b, luma, max, bins };
}

// Separable box blur helper on an RGBA buffer for fast bokeh background blur and unsharp masking.
function boxBlurRgba(src, width, height, radius) {
  const r = Math.max(1, Math.min(18, Math.round(radius)));
  const tmp = new Uint8ClampedArray(src.length);
  const dst = new Uint8ClampedArray(src.length);
  const windowSize = r * 2 + 1;

  for (let y = 0; y < height; y++) {
    const row = y * width * 4;
    let sr = 0,
      sg = 0,
      sb = 0;
    for (let k = -r; k <= r; k++) {
      const cx = Math.max(0, Math.min(width - 1, k));
      const p = row + cx * 4;
      sr += src[p];
      sg += src[p + 1];
      sb += src[p + 2];
    }
    for (let x = 0; x < width; x++) {
      const o = row + x * 4;
      tmp[o] = Math.round(sr / windowSize);
      tmp[o + 1] = Math.round(sg / windowSize);
      tmp[o + 2] = Math.round(sb / windowSize);
      tmp[o + 3] = src[o + 3];
      const rem = row + Math.max(0, x - r) * 4;
      const add = row + Math.min(width - 1, x + r + 1) * 4;
      sr += src[add] - src[rem];
      sg += src[add + 1] - src[rem + 1];
      sb += src[add + 2] - src[rem + 2];
    }
  }

  for (let x = 0; x < width; x++) {
    let sr = 0,
      sg = 0,
      sb = 0;
    for (let k = -r; k <= r; k++) {
      const cy = Math.max(0, Math.min(height - 1, k));
      const p = (cy * width + x) * 4;
      sr += tmp[p];
      sg += tmp[p + 1];
      sb += tmp[p + 2];
    }
    for (let y = 0; y < height; y++) {
      const o = (y * width + x) * 4;
      dst[o] = Math.round(sr / windowSize);
      dst[o + 1] = Math.round(sg / windowSize);
      dst[o + 2] = Math.round(sb / windowSize);
      dst[o + 3] = tmp[o + 3];
      const rem = (Math.max(0, y - r) * width + x) * 4;
      const add = (Math.min(height - 1, y + r + 1) * width + x) * 4;
      sr += tmp[add] - tmp[rem];
      sg += tmp[add + 1] - tmp[rem + 1];
      sb += tmp[add + 2] - tmp[rem + 2];
    }
  }
  return dst;
}

// Apply edge-preserving skin smoothing, unsharp-mask sharpening and feathered bokeh background blur.
export function applySpatialBuffer(
  data,
  width,
  height,
  settings,
  mask = null,
  minX = 0,
) {
  const skinAmt = Math.max(0, Math.min(100, settings.skinSmooth || 0)) / 100;
  const sharpAmt = Math.max(0, Math.min(100, settings.sharpen || 0)) / 100;
  const bgAmt = Math.max(0, Math.min(100, settings.bgBlur || 0)) / 100;
  if (!skinAmt && !sharpAmt && !bgAmt) return data;

  const scaleRadius = Math.max(1, Math.round(Math.max(width, height) / 420));
  const detailBlur =
    skinAmt || sharpAmt
      ? boxBlurRgba(data, width, height, Math.max(1, scaleRadius * 2))
      : null;
  const bokehBlur = bgAmt
    ? boxBlurRgba(data, width, height, Math.max(2, Math.round(scaleRadius * (2 + bgAmt * 6))))
    : null;

  const subject = mask || { x: 0.2, y: 0.12, w: 0.6, h: 0.76 };
  const rx = Math.max(1, (subject.w * width) / 2);
  const ry = Math.max(1, (subject.h * height) / 2);
  const cx = subject.x * width + rx;
  const cy = subject.y * height + ry;

  const startX = Math.max(0, minX);
  for (let y = 0; y < height; y++) {
    const dy = (y + 0.5 - cy) / ry;
    const dy2 = dy * dy;
    for (let x = startX; x < width; x++) {
      const i = (y * width + x) * 4;
      let r = data[i];
      let g = data[i + 1];
      let b = data[i + 2];

      const dx = (x + 0.5 - cx) / rx;
      const dist = Math.sqrt(dx * dx + dy2);
      const insideSubject = mask ? dist <= 1.0 : true;

      if (skinAmt > 0 && insideSubject && detailBlur) {
        const br = detailBlur[i];
        const bg = detailBlur[i + 1];
        const bb = detailBlur[i + 2];
        const diff = Math.abs(r - br) + Math.abs(g - bg) + Math.abs(b - bb);
        const luma = 0.299 * r + 0.587 * g + 0.114 * b;
        const cb = 128 - 0.168736 * r - 0.331264 * g + 0.5 * b;
        const cr = 128 + 0.5 * r - 0.418688 * g - 0.081312 * b;
        const isSkin = luma > 55 && cb >= 77 && cb <= 127 && cr >= 133 && cr <= 173;
        if (isSkin && diff < 72) {
          const edgeKeep = 1 - diff / 72;
          const blend = skinAmt * 0.85 * edgeKeep * edgeKeep;
          const blurLuma = 0.299 * br + 0.587 * bg + 0.114 * bb;
          const targetLuma = luma + (blurLuma - luma) * blend;
          const chromaBlend = blend * 0.55;
          r += (br - r) * chromaBlend;
          g += (bg - g) * chromaBlend;
          b += (bb - b) * chromaBlend;
          const mixedLuma = 0.299 * r + 0.587 * g + 0.114 * b;
          const lumaDelta = targetLuma - mixedLuma;
          r += lumaDelta;
          g += lumaDelta;
          b += lumaDelta;
        }
      }

      if (sharpAmt > 0 && insideSubject && detailBlur) {
        const gain = sharpAmt * 0.9;
        r += (r - detailBlur[i]) * gain;
        g += (g - detailBlur[i + 1]) * gain;
        b += (b - detailBlur[i + 2]) * gain;
      }

      if (bgAmt > 0 && bokehBlur && dist > 0.85) {
        const feather = Math.min(1, (dist - 0.85) / 0.4);
        const mix = feather * feather * (0.35 + bgAmt * 0.65);
        r += (bokehBlur[i] - r) * mix;
        g += (bokehBlur[i + 1] - g) * mix;
        b += (bokehBlur[i + 2] - b) * mix;
      }

      data[i] = Math.max(0, Math.min(255, Math.round(r)));
      data[i + 1] = Math.max(0, Math.min(255, Math.round(g)));
      data[i + 2] = Math.max(0, Math.min(255, Math.round(b)));
    }
  }
  return data;
}

function prepareDraw(canvas, img, settings, luts, max, opaque, skipSpatial = false) {
  const source = settings.crop || full;
  const { naturalWidth: w, naturalHeight: h } = img;
  const sw = source.w * w,
    sh = source.h * h;
  const scale = Math.min(1, max / Math.max(sw, sh));
  const width = Math.max(1, Math.round(sw * scale)),
    height = Math.max(1, Math.round(sh * scale));
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (opaque) {
    ctx.fillStyle = "white";
    ctx.fillRect(0, 0, width, height);
  }
  ctx.drawImage(img, source.x * w, source.y * h, sw, sh, 0, 0, width, height);
  const mask = settings.mask && projection(settings.mask, source);
  const spatial = !skipSpatial && hasSpatialEffects(settings);
  if (!hasAdjustments(settings) && !spatial) return null;
  const apply = hasAdjustments(settings)
    ? transform(
        settings,
        settings.matching ? matchCurve(settings.matching) : luts[settings.look],
      )
    : null;
  const rows = Math.max(1, Math.floor(1048576 / width));
  return { ctx, width, height, mask, apply, rows, spatial };
}

export function draw(
  canvas,
  img,
  settings,
  luts,
  max = Infinity,
  opaque = false,
  split = null,
  skipSpatial = false,
) {
  const plan = prepareDraw(canvas, img, settings, luts, max, opaque, skipSpatial);
  const splitX =
    typeof split === "number" && split > 0 && split < 1
      ? Math.round(canvas.width * split)
      : 0;
  if (plan) {
    const { ctx, width, height, mask, apply, rows, spatial } = plan;
    if (apply) {
      for (let y = 0; y < height; y += rows) {
        const pixels = ctx.getImageData(0, y, width, Math.min(rows, height - y));
        processRows(pixels.data, apply, width, height, mask, y, splitX);
        ctx.putImageData(pixels, 0, y);
      }
    }
    if (spatial) {
      const frame = ctx.getImageData(0, 0, width, height);
      if (!gpuRetouch(frame.data, width, height, settings, mask, splitX)) {
        applySpatialBuffer(frame.data, width, height, settings, mask, splitX);
      }
      ctx.putImageData(frame, 0, 0);
    }
  }
  if (splitX > 0 && !skipSpatial) {
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    ctx.fillStyle = "#ff7a18";
    ctx.fillRect(splitX - 1, 0, 2, canvas.height);
  }
}

// Cooperative full-resolution render that yields between strips so interactive previews stay responsive.
export async function drawAsync(
  canvas,
  img,
  settings,
  luts,
  {
    max = Infinity,
    opaque = false,
    shouldYield = () => false,
    yieldNow = () => new Promise((resolve) => setTimeout(resolve, 0)),
    shouldCancel = () => false,
    now = () => performance.now(),
    nativeRetouch = null,
  } = {},
) {
  if (shouldCancel()) return false;
  const useNative = Boolean(nativeRetouch);
  const plan = prepareDraw(canvas, img, settings, luts, max, opaque, useNative);
  if (plan) {
    const { ctx, width, height, mask, apply, rows, spatial } = plan;
    let sliceStart = now();
    if (apply) {
      for (let y = 0; y < height; y += rows) {
        if (shouldCancel()) return false;
        if (y > 0 && shouldYield(sliceStart)) {
          await yieldNow();
          if (shouldCancel()) return false;
          sliceStart = now();
        }
        const pixels = ctx.getImageData(0, y, width, Math.min(rows, height - y));
        processRows(pixels.data, apply, width, height, mask, y);
        ctx.putImageData(pixels, 0, y);
      }
    }
    if (spatial) {
      if (shouldCancel()) return false;
      if (shouldYield(sliceStart)) {
        await yieldNow();
        if (shouldCancel()) return false;
      }
      const frame = ctx.getImageData(0, 0, width, height);
      if (!gpuRetouch(frame.data, width, height, settings, mask, 0)) {
        applySpatialBuffer(frame.data, width, height, settings, mask, 0);
      }
      ctx.putImageData(frame, 0, 0);
    }
  }
  if (useNative) {
    if (shouldCancel()) return false;
    await nativeRetouch(canvas);
  }
  return true;
}
