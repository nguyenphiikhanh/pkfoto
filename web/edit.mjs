import { matchCurve } from "./references.mjs";
export const defaults = () => ({
  look: 0,
  matching: null,
  light: 0,
  contrast: 0,
  sat: 0,
  crop: null,
  mask: null,
});
export const full = { x: 0, y: 0, w: 1, h: 1 };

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

// Combine channel transforms once per render. No temporary full-size frame is needed.
export function transform(settings, lut) {
  const exp = 2 ** (settings.light / 50);
  const contrast = 1 + settings.contrast / 100;
  const sat = 1 + settings.sat / 100;
  const index = (v) =>
    Math.max(0, Math.min(255, Math.round((v * exp - 128) * contrast + 128)));
  if (sat === 1) {
    const [r, g, b] = lut.map((channel) =>
      Uint8Array.from({ length: 256 }, (_, v) => channel[index(v)]),
    );
    return (data, start, end) => {
      for (let i = start; i < end; i += 4) {
        data[i] = r[data[i]];
        data[i + 1] = g[data[i + 1]];
        data[i + 2] = b[data[i + 2]];
      }
    };
  }
  const [red, green, blue] = lut;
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

// Each masked scanline contributes a single horizontal span inside the ellipse.
export function processRows(data, apply, width, height, mask, offset = 0) {
  if (!mask) {
    apply(data, 0, data.length);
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
    const x0 = Math.max(0, Math.ceil(cx - dx - 0.5));
    const x1 = Math.min(width, Math.floor(cx + dx - 0.5) + 1);
    if (x0 < x1) apply(data, i + x0 * 4, i + x1 * 4);
  }
  return data;
}

export function adjust(data, settings, lut) {
  return processRows(data, transform(settings, lut));
}

function prepareDraw(canvas, img, settings, luts, max, opaque) {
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
  if (
    !settings.matching &&
    !settings.look &&
    !settings.light &&
    !settings.contrast &&
    !settings.sat
  )
    return null;
  const mask = settings.mask && projection(settings.mask, source);
  const apply = transform(
    settings,
    settings.matching ? matchCurve(settings.matching) : luts[settings.look],
  );
  // Keep pixel readbacks under 4 MiB per strip even on large exports.
  const rows = Math.max(1, Math.floor(1048576 / width));
  return { ctx, width, height, mask, apply, rows };
}

export function draw(
  canvas,
  img,
  settings,
  luts,
  max = Infinity,
  opaque = false,
) {
  const plan = prepareDraw(canvas, img, settings, luts, max, opaque);
  if (!plan) return;
  const { ctx, width, height, mask, apply, rows } = plan;
  for (let y = 0; y < height; y += rows) {
    const pixels = ctx.getImageData(0, y, width, Math.min(rows, height - y));
    processRows(pixels.data, apply, width, height, mask, y);
    ctx.putImageData(pixels, 0, y);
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
  } = {},
) {
  if (shouldCancel()) return false;
  const plan = prepareDraw(canvas, img, settings, luts, max, opaque);
  if (!plan) return true;
  const { ctx, width, height, mask, apply, rows } = plan;
  let sliceStart = now();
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
  return true;
}
