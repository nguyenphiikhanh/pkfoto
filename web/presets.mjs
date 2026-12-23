// Portable preset normalization, validation and JSON bundle import/export.
// Supports both native PK-Foto presets and common legacy parameter aliases.
import { defaults } from "./edit.mjs";

const SLIDER_KEYS = [
  "light",
  "contrast",
  "sat",
  "temp",
  "tint",
  "highlights",
  "shadows",
  "vibrance",
  "faceSlim",
  "chinLength",
  "noseSlim",
  "mouthSmile",
  "forehead",
];

const POSITIVE_KEYS = [
  "vignette",
  "blemish",
  "skinSmooth",
  "skinWhiten",
  "darkCircles",
  "contour3d",
  "sharpen",
  "eyeEnlarge",
  "teethWhiten",
  "eyeBrighten",
  "lipIntensity",
  "blush",
  "browEnhance",
  "hairPolish",
  "clothSmooth",
  "bgBlur",
  "bgClean",
];

const VALID_FILTERS = new Set([
  "none",
  "oxygen",
  "porcelain",
  "soft",
  "film",
  "vintage",
  "cinematic",
]);
const VALID_LIP_COLORS = new Set(["rose", "coral", "berry", "nude", "crimson"]);
const VALID_BG_MODES = new Set([
  "original",
  "white",
  "blue",
  "red",
  "gray",
  "dark",
  "custom",
]);

const ALIASES = {
  exposure: "light",
  brightness: "light",
  saturation: "sat",
  temperature: "temp",
  warmth: "temp",
  highlight: "highlights",
  shadow: "shadows",
  vividness: "vibrance",
  smoothing: "skinSmooth",
  skin: "skinSmooth",
  sharpness: "sharpen",
  clarity: "sharpen",
  bokeh: "bgBlur",
  backgroundBlur: "bgBlur",
  acne: "blemish",
  whitening: "skinWhiten",
  slimFace: "faceSlim",
  teeth: "teethWhiten",
  lipstick: "lipIntensity",
  clothing: "clothSmooth",
};

function clampSlider(value, min = -100, max = 100) {
  const n = Number(value);
  if (!Number.isFinite(n)) return 0;
  return Math.max(min, Math.min(max, Math.round(n)));
}

export function normalizePreset(raw, fallbackName = "") {
  if (!raw || typeof raw !== "object") return null;
  const base = defaults();
  const src = raw.settings && typeof raw.settings === "object" ? raw.settings : raw;
  for (const [alias, canonical] of Object.entries(ALIASES)) {
    if (src[canonical] === undefined && src[alias] !== undefined) {
      const min = POSITIVE_KEYS.includes(canonical) ? 0 : -100;
      base[canonical] = clampSlider(src[alias], min, 100);
    }
  }
  for (const key of SLIDER_KEYS) {
    if (src[key] !== undefined) base[key] = clampSlider(src[key], -100, 100);
  }
  for (const key of POSITIVE_KEYS) {
    if (src[key] !== undefined) base[key] = clampSlider(src[key], 0, 100);
  }
  const look = Number(src.look);
  base.look = Number.isInteger(look) && look >= 0 && look <= 3 ? look : 0;
  if (typeof src.filter === "string" && VALID_FILTERS.has(src.filter)) {
    base.filter = src.filter;
  }
  if (typeof src.lipColor === "string" && VALID_LIP_COLORS.has(src.lipColor)) {
    base.lipColor = src.lipColor;
  }
  if (typeof src.bgMode === "string" && VALID_BG_MODES.has(src.bgMode)) {
    base.bgMode = src.bgMode;
  }
  if (
    src.matching &&
    Array.isArray(src.matching.source) &&
    Array.isArray(src.matching.target) &&
    src.matching.source.length === 3 &&
    src.matching.target.length === 3
  ) {
    base.matching = {
      source: src.matching.source,
      target: src.matching.target,
      name: String(src.matching.name || "").slice(0, 100),
    };
  }
  const name =
    typeof raw.name === "string" && raw.name.trim()
      ? raw.name.trim().slice(0, 60)
      : fallbackName;
  return { ...base, ...(name ? { name } : {}) };
}

export function serializePresetBundle(presets) {
  return JSON.stringify(
    {
      format: "pk-foto-presets-v1",
      presets: presets
        .map((p, idx) => normalizePreset(p, `Preset ${idx + 1}`))
        .filter(Boolean),
    },
    null,
    2,
  );
}

export function parsePresetBundle(text) {
  let parsed;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw Error("Invalid preset JSON");
  }
  const list = Array.isArray(parsed)
    ? parsed
    : Array.isArray(parsed?.presets)
      ? parsed.presets
      : parsed && typeof parsed === "object"
        ? [parsed]
        : null;
  if (!list) throw Error("Unsupported preset format");
  const normalized = list.map((item) => normalizePreset(item)).filter(Boolean);
  if (!normalized.length) throw Error("No valid presets found");
  return normalized.slice(0, 200);
}
