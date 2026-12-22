import { bindHardware } from "./hardware.mjs";
import { profile, library } from "./references.mjs";
import * as locales from "./text.mjs";
import {
  defaults,
  draw,
  drawAsync,
  computeHistogram,
  mutate,
  move,
  region,
  full,
} from "./edit.mjs";
import {
  normalizePreset,
  serializePresetBundle,
  parsePresetBundle,
} from "./presets.mjs";
import { access } from "./access.mjs";
import { createScheduler } from "./scheduler.mjs";
const $ = (id) => document.getElementById(id);
const { invoke } = window.__TAURI__.core;
const main = document.querySelector("main"),
  dialog = document.getElementById("notice").closest("dialog"),
  canvas = document.querySelector("section canvas"),
  histCanvas = $("histogram");
const sliders = [
  "light",
  "contrast",
  "highlights",
  "shadows",
  "temp",
  "tint",
  "sat",
  "vibrance",
  "skinSmooth",
  "sharpen",
  "bgBlur",
];
const positiveSliders = new Set(["skinSmooth", "sharpen", "bgBlur"]);
const sessionKey = "pk-editor-v1";
const scheduler = createScheduler();
let photos = [],
  current,
  preview,
  luts,
  lang,
  queue,
  mode,
  drag,
  guard,
  slider,
  comparing = false,
  zoomMode = "fit",
  tetherTimer = null,
  loaded = false,
  busy = false,
  exporting = false,
  exportPaused = false;
const presets = JSON.parse(localStorage.presets || "[]");

function message(text) {
  $("status").textContent = text;
}
function persist() {
  try {
    if (!photos.length) {
      localStorage.removeItem(sessionKey);
      return true;
    }
    // Only opaque source IDs and edit metadata are stored. Keep image bytes in their original files.
    localStorage.setItem(
      sessionKey,
      JSON.stringify({
        photos: photos.map(({ id, name, settings }) => ({
          id,
          name,
          settings,
        })),
        current: current?.id,
        queue,
      }),
    );
    return true;
  } catch {
    message(lang.savedError);
    return false;
  }
}
function initialize(colors) {
  luts = colors;
  if (!loaded) {
    loaded = true;
    refreshLibrary();
    const saved = JSON.parse(localStorage.getItem(sessionKey) || "null");
    if (saved) {
      saved.photos.forEach(append);
      queue = saved.queue;
      select(photos.find((p) => p.id === saved.current) || photos[0]);
    }
  }
  render();
}
function showQueue() {
  $("pauseExport").hidden = !exporting;
  $("pauseExport").disabled = exportPaused;
  $("resume").hidden = exporting || !queue;
  if (queue && !exporting)
    $("resume").textContent = lang.resume + " · " + queue.jobs.length;
}
function options() {
  $("presets").replaceChildren(
    new Option(lang.empty, ""),
    ...presets.map(
      (p, i) => new Option(p?.name || lang.presets + " " + (i + 1), String(i)),
    ),
  );
}
function setTetherLabel() {
  const label = $("tether").querySelector("span") || $("tether");
  label.textContent = tetherTimer ? lang.tetherStop : lang.tether;
  const barCam = $("barCamera");
  if (barCam) {
    if (tetherTimer) barCam.setAttribute("data-camera-state", "connected");
    else barCam.removeAttribute("data-camera-state");
  }
}
function language(code) {
  lang = locales[code] || locales.en;
  document.documentElement.lang = code;
  $("dialogLanguage").value = $("language").value = code;
  if ($("splashLanguage")) $("splashLanguage").value = code;
  document
    .querySelectorAll("[data-t]")
    .forEach((el) => (el.textContent = lang[el.dataset.t]));
  document
    .querySelectorAll("[data-placeholder]")
    .forEach((el) => (el.placeholder = lang[el.dataset.placeholder]));
  options();
  showQueue();
  setTetherLabel();
  tool(mode);
  guard?.refresh();
  renderPack(lastPack);
  displayReferences();
}
$("language").onchange = $("dialogLanguage").onchange = (e) =>
  language((localStorage.language = e.target.value));
if ($("splashLanguage")) {
  $("splashLanguage").onchange = (e) =>
    language((localStorage.language = e.target.value));
}

function drawHistogram() {
  const ctx = histCanvas.getContext("2d");
  ctx.clearRect(0, 0, histCanvas.width, histCanvas.height);
  if (!preview || !canvas.width || !canvas.height) return;
  const pCtx = canvas.getContext("2d", { willReadFrequently: true });
  const data = pCtx.getImageData(0, 0, canvas.width, canvas.height).data;
  const stride = Math.max(1, Math.floor((canvas.width * canvas.height) / 40000));
  const hist = computeHistogram(data, 64, stride);
  if (!hist.max) return;
  const w = histCanvas.width,
    h = histCanvas.height,
    step = w / hist.bins;
  const channels = [
    [hist.r, "rgba(255,95,86,0.45)"],
    [hist.g, "rgba(110,231,135,0.45)"],
    [hist.b, "rgba(96,165,250,0.45)"],
    [hist.luma, "rgba(240,244,248,0.65)"],
  ];
  for (const [arr, color] of channels) {
    ctx.beginPath();
    ctx.moveTo(0, h);
    for (let i = 0; i < hist.bins; i++) {
      const y = h - (arr[i] / hist.max) * (h - 4);
      ctx.lineTo((i + 0.5) * step, y);
    }
    ctx.lineTo(w, h);
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.fill();
  }
}

function render() {
  const s = { ...defaults(), ...(current?.settings || {}) };
  $("matching").textContent = s.matching?.name || "";
  $("look").selectedIndex = s.matching ? 4 : s.look;
  $("addRef").disabled = !preview;
  for (const button of $("refs").querySelectorAll(".match"))
    button.disabled = !preview;
  for (const key of sliders) $(key + "Value").value = $(key).value = s[key] || 0;
  for (const el of document.querySelectorAll(
    "aside .operator-body input,aside .operator-body select,aside .operator-body button,#tools button",
  ))
    el.disabled = !current;
  if ($("photoCount")) $("photoCount").textContent = String(photos.length);
  $("importPresets").disabled = false;
  $("exportPresets").disabled = !presets.length;
  $("face").disabled = !preview || exporting;
  $("clear").disabled = !photos.length || exporting;
  $("export").disabled = !current || exporting;
  $("resume").disabled = exporting;
  $("format").disabled = !current || exporting;
  $("quality").hidden = $("format").value !== "jpg";
  $("quality").disabled = !current || exporting;
  $("destination").disabled = !current || exporting;
  $("compare").disabled = !preview;
  $("compare").setAttribute("aria-pressed", String(comparing));
  $("autoFace").disabled = !preview;
  $("zoom").disabled = !preview;
  $("tether").setAttribute("aria-pressed", String(!!tetherTimer));
  setTetherLabel();
  $("undo").disabled = !current?.undo.length;
  $("redo").disabled = !current?.redo.length;
  $("unmask").hidden = !s.mask;
  $("uncrop").hidden = !s.crop;
  canvas.hidden = !preview;
  $("empty").hidden = !!current;
  showQueue();
  if (preview) {
    const rev = scheduler.nextEditRevision();
    const targetPhoto = current;
    const targetPreview = preview;
    const settingsSnapshot = targetPhoto.settings;
    const opaque = $("format").value === "jpg";
    const split = comparing ? 0.5 : null;
    scheduler.schedulePreview(rev, () => {
      if (current !== targetPhoto || preview !== targetPreview) return;
      try {
        draw(canvas, targetPreview, settingsSnapshot, luts, 1500, opaque, split);
        applyZoom();
        drawHistogram();
      } catch {
        message(lang.bad);
      }
    });
  } else {
    scheduler.cancelPreview();
    applyZoom();
    drawHistogram();
  }
}
function applyZoom() {
  const stage = canvas.parentNode;
  if (!preview || zoomMode === "fit") {
    stage.classList.remove("zoomed");
    canvas.style.width = "";
    canvas.style.height = "";
    return;
  }
  const factor = Number(zoomMode) || 1;
  stage.classList.add("zoomed");
  canvas.style.width = Math.round(canvas.width * factor) + "px";
  canvas.style.height = Math.round(canvas.height * factor) + "px";
}
function update(changes, merge = false) {
  mutate(current, { ...current.settings, ...changes }, merge);
  render();
  persist();
}
const sliderGroups = [
  {
    id: "group-color",
    titleKey: "sectionTone",
    keys: [
      "light",
      "contrast",
      "highlights",
      "shadows",
      "temp",
      "tint",
      "sat",
      "vibrance",
    ],
  },
  {
    id: "group-portrait",
    titleKey: "sectionPortrait",
    keys: ["skinSmooth", "sharpen"],
  },
  {
    id: "group-background",
    titleKey: "sectionBackground",
    keys: ["bgBlur"],
  },
];
for (const group of sliderGroups) {
  const wrap = document.createElement("div");
  wrap.className = "slider-group";
  wrap.id = group.id;
  const heading = document.createElement("h4");
  heading.className = "studio-section-title";
  heading.dataset.t = group.titleKey;
  wrap.append(heading);
  for (const key of group.keys) {
    const input = document.createElement("input"),
      label = document.createElement("label"),
      output = document.createElement("output"),
      name = document.createElement("span");
    name.dataset.t = key;
    input.type = "range";
    input.min = positiveSliders.has(key) ? 0 : -100;
    input.max = 100;
    input.id = key;
    label.htmlFor = key;
    output.id = key + "Value";
    label.append(name, output);
    wrap.append(label, input);
    input.oninput = () => {
      update({ [key]: +input.value }, slider === key);
      slider = key;
    };
    input.onchange = input.onblur = () => {
      slider = null;
    };
  }
  $("sliders").append(wrap);
}

// Bind LK Magic-style vertical orange icon rail on the right edge
let highlightTimer;
const menuTargets = {
  color: "sec-color",
  portrait: "group-portrait",
  background: "group-background",
  presets: "sec-presets",
  export: "sec-export",
};
for (const item of document.querySelectorAll(".operator-bar .bar-item")) {
  item.onclick = () => {
    const kind = item.dataset.menu;
    if (kind === "camera") {
      $("tether").click();
      return;
    }
    for (const btn of document.querySelectorAll(".operator-bar .bar-item")) {
      const isCurrent = btn === item;
      btn.classList.toggle("active", isCurrent);
      btn.setAttribute("aria-selected", String(isCurrent));
    }
    const target = $(menuTargets[kind]);
    if (!target) return;
    target.scrollIntoView({ behavior: "smooth", block: "nearest" });
    document
      .querySelectorAll(".is-highlighted")
      .forEach((el) => el.classList.remove("is-highlighted"));
    target.classList.add("is-highlighted");
    clearTimeout(highlightTimer);
    highlightTimer = setTimeout(() => target.classList.remove("is-highlighted"), 900);
  };
}
function tool(value) {
  mode = value;
  drag = null;
  $("region").hidden = true;
  $("hint").textContent = mode ? lang[mode + "Hint"] : "";
  canvas.classList.toggle("selecting", !!mode);
  for (const type of ["crop", "mask"])
    $(type).setAttribute("aria-pressed", String(mode === type));
}
for (const type of ["crop", "mask"]) {
  $(type).onclick = () => tool(mode === type ? null : type);
  $("un" + type).onclick = () => {
    tool(null);
    update({ [type]: null });
  };
}
for (const direction of ["undo", "redo"])
  $(direction).onclick = () => {
    tool(null);
    move(current, direction);
    render();
    persist();
  };
$("compare").onclick = () => {
  comparing = !comparing;
  render();
};
$("zoom").onchange = () => {
  zoomMode = $("zoom").value;
  applyZoom();
};
$("autoFace").onclick = () =>
  task(async () => {
    if (!preview || !current) return;
    const sampleCanvas = document.createElement("canvas");
    const scale = Math.min(1, 640 / Math.max(preview.naturalWidth, preview.naturalHeight));
    const sw = Math.max(1, Math.round(preview.naturalWidth * scale));
    const sh = Math.max(1, Math.round(preview.naturalHeight * scale));
    sampleCanvas.width = sw;
    sampleCanvas.height = sh;
    const sCtx = sampleCanvas.getContext("2d", { willReadFrequently: true });
    sCtx.drawImage(preview, 0, 0, sw, sh);
    const rgba = sCtx.getImageData(0, 0, sw, sh).data;
    sampleCanvas.width = 0;
    const faces = await invoke("ai_detect_faces", rgba.buffer, {
      headers: { "x-width": String(sw), "x-height": String(sh) },
    });
    if (!faces?.length) {
      message(lang.noFaceFound);
      return;
    }
    let { x, y, w, h, landmarks } = faces[0];
    if (landmarks?.length === 106) {
      const xs = landmarks.map(p => p[0]), ys = landmarks.map(p => p[1]);
      const cx = (Math.min(...xs) + Math.max(...xs)) / 2;
      const cy = (Math.min(...ys) + Math.max(...ys)) / 2;
      // Limit recentering to preserve forehead coverage on partial profiles.
      x = Math.max(0, Math.min(1-w, x + Math.max(-w*.1, Math.min(w*.1, cx-x-w/2))));
      y = Math.max(0, Math.min(1-h, y + Math.max(-h*.1, Math.min(h*.1, cy-y-h/2))));
    }
    update({ mask: { x, y, w, h } });
  });
async function stopTether() {
  if (tetherTimer) {
    clearInterval(tetherTimer);
    tetherTimer = null;
  }
  try {
    await invoke("camera_disconnect");
  } catch {
    // Ignore disconnect failures when already closed.
  }
  render();
}
$("tether").onclick = () =>
  task(async () => {
    if (tetherTimer) {
      await stopTether();
      message("");
      return;
    }
    const connected = await invoke("camera_connect_folder", {
      autoImport: true,
      applyActivePreset: false,
    });
    if (!connected) return;
    message(lang.tetherConnected);
    tetherTimer = setInterval(async () => {
      if (dialog.open) return stopTether();
      try {
        const incoming = await invoke("camera_poll");
        if (incoming?.length) {
          const startIdx = photos.length;
          incoming.forEach(append);
          persist();
          if (!exporting) await select(photos[startIdx]);
        }
      } catch (e) {
        if (guard.failure(e)) await stopTether();
      }
    }, 1500);
    render();
  });
window.addEventListener("keydown", (e) => {
  if (main.inert || !current) return;
  if (e.target.tagName === "INPUT") return;
  if (e.key === "\\") {
    comparing = !comparing;
    return render();
  }
  if (e.key === "Escape") return tool(null);
  if (!(e.ctrlKey || e.metaKey) || !["z", "y"].includes(e.key.toLowerCase()))
    return;
  e.preventDefault();
  $(e.shiftKey || e.key.toLowerCase() === "y" ? "redo" : "undo").click();
});
function point(e) {
  const box = canvas.getBoundingClientRect();
  const clamp = (v) => Math.max(0, Math.min(1, v));
  return {
    x: clamp((e.clientX - box.left) / box.width),
    y: clamp((e.clientY - box.top) / box.height),
  };
}
canvas.onpointerdown = (e) => {
  if (!mode || e.button !== 0) return;
  drag = point(e);
  canvas.setPointerCapture(e.pointerId);
};
canvas.onpointermove = (e) => {
  if (!drag) return;
  const area = region(drag, point(e)),
    box = canvas.getBoundingClientRect(),
    parent = canvas.parentNode.getBoundingClientRect();
  $("region").hidden = false;
  Object.assign($("region").style, {
    left: box.left - parent.left + area.x * box.width + "px",
    top: box.top - parent.top + area.y * box.height + "px",
    width: area.w * box.width + "px",
    height: area.h * box.height + "px",
    borderRadius: mode === "mask" ? "50%" : "0",
  });
};
canvas.onpointerup = (e) => {
  if (!drag) return;
  const area = region(drag, point(e), current.settings.crop || full);
  if (area.w * preview.naturalWidth >= 1 && area.h * preview.naturalHeight >= 1)
    update({ [mode]: area });
  tool(null);
};
canvas.onpointercancel = () => tool(null);

async function load(id, priority = "interactive") {
  const bytes = await invoke("read_image", { id, priority });
  const img = new Image(),
    url = URL.createObjectURL(new Blob([bytes]));
  try {
    img.src = url;
    await img.decode();
    return img;
  } finally {
    URL.revokeObjectURL(url);
  }
}
async function select(photo) {
  const { photoRevision } = scheduler.nextPhotoRevision();
  current = photo;
  preview = null;
  slider = null;
  tool(null);
  if (!exporting) message("");
  render();
  persist();
  for (const p of photos) p.button.classList.toggle("active", p === photo);
  if (!photo) return;
  const release = scheduler.beginInteractive();
  try {
    const img = await load(photo.id, "interactive");
    if (scheduler.isCurrentPhoto(photoRevision) && current === photo) {
      preview = img;
      render();
    }
  } catch (e) {
    if (
      scheduler.isCurrentPhoto(photoRevision) &&
      current === photo &&
      !guard.failure(e)
    )
      message(lang.bad);
  } finally {
    release();
  }
}
function append({ id, name, settings = defaults() }) {
  const button = document.createElement("button"),
    photo = { id, name, button, settings, undo: [], redo: [] };
  button.textContent = name;
  button.onclick = () => select(photo);
  photos.push(photo);
  $("list").append(button);
}
async function task(action) {
  if (busy || main.inert) return;
  busy = main.inert = true;
  try {
    await action();
  } catch (e) {
    if (!guard.failure(e)) message(lang.bad);
  } finally {
    busy = false;
    main.inert = dialog.open;
  }
}
$("add").onclick = $("empty").onclick = () =>
  task(async () => {
    const files = await invoke("choose_images");
    if (!files?.length) return;
    const index = photos.length;
    files.forEach(append);
    await select(photos[index]);
  });
$("clear").onclick = () =>
  task(async () => {
    if (exporting) return;
    if (!confirm(lang.confirm)) return;
    await invoke("clear_images");
    photos = [];
    queue = null;
    $("list").replaceChildren();
    select(null);
  });
$("look").onchange = () =>
  update({ look: $("look").selectedIndex, matching: null });
$("format").onchange = render;
$("apply").onclick = () => {
  const settings = current.settings;
  for (const photo of photos)
    if (photo !== current) mutate(photo, { ...settings });
  persist();
};
$("reset").onclick = () => {
  tool(null);
  update(defaults());
};
$("save").onclick = () => {
  const name = $("presetName").value.trim();
  const preset = normalizePreset(
    { ...current.settings, ...(name ? { name } : {}) },
    "",
  );
  presets.push(preset);
  $("presetName").value = "";
  localStorage.presets = JSON.stringify(presets);
  options();
  $("presets").selectedIndex = presets.length;
  $("exportPresets").disabled = !presets.length;
};
$("presets").onchange = () => {
  if ($("presets").value) {
    const picked = normalizePreset(presets[$("presets").value]);
    if (picked) {
      const { name: _name, ...settings } = picked;
      update(settings);
    }
  }
};
$("remove").onclick = () => {
  if (!$("presets").value) return;
  presets.splice(+$("presets").value, 1);
  localStorage.presets = JSON.stringify(presets);
  options();
  $("exportPresets").disabled = !presets.length;
};
$("exportPresets").onclick = () => {
  if (!presets.length) return;
  const blob = new Blob([serializePresetBundle(presets)], {
    type: "application/json",
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = "pk-foto-presets.json";
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};
$("importPresets").onclick = () => $("presetFile").click();
$("presetFile").onchange = async (e) => {
  const file = e.target.files?.[0];
  e.target.value = "";
  if (!file) return;
  try {
    const imported = parsePresetBundle(await file.text());
    presets.push(...imported);
    localStorage.presets = JSON.stringify(presets);
    options();
    $("exportPresets").disabled = !presets.length;
    message(lang.presetImported + " (" + imported.length + ")");
  } catch {
    message(lang.presetError);
  }
};

async function exportOne(
  { id, name, settings },
  format,
  face = false,
  { cooperative = false, shouldCancel = () => false, quality = 0.95 } = {},
) {
  const jpeg = format === "jpg";
  if (cooperative && scheduler.shouldYield())
    await scheduler.yieldToInteractive();
  if (shouldCancel()) return false;
  const img = await load(id, cooperative ? "background" : "interactive");
  if (shouldCancel()) return false;
  const out = document.createElement("canvas");
  try {
    if (cooperative) {
      const completed = await drawAsync(out, img, settings, luts, {
        max: Infinity,
        opaque: jpeg,
        shouldYield: (sliceStart) => scheduler.shouldYield(sliceStart),
        yieldNow: () => scheduler.yieldToInteractive(),
        shouldCancel,
      });
      if (!completed) return false;
    } else {
      draw(out, img, settings, luts, Infinity, jpeg);
    }
    if (cooperative && scheduler.shouldYield())
      await scheduler.yieldToInteractive();
    if (shouldCancel()) return false;
    const blob = await new Promise((resolve) =>
      out.toBlob(resolve, jpeg ? "image/jpeg" : "image/png", quality),
    );
    if (!blob) throw Error("Encode failed");
    const stem = Array.from(
      new TextEncoder().encode(name.replace(/\.[^.]+$/, "")),
      (b) => b.toString(16).padStart(2, "0"),
    ).join("");
    const headers = {
      "x-name": stem,
      "x-source": id,
      "x-format": format,
    };
    if (face) headers["x-face-mau"] = "1";
    await invoke("export", await blob.arrayBuffer(), { headers });
    return true;
  } finally {
    out.width = 0;
  }
}
$("face").onclick = () =>
  task(async () => {
    if (exporting) return;
    if (!(await invoke("choose_output", { source: false, subfolder: false })))
      return;
    try {
      await exportOne(current, "jpg", true, {
        quality: Number($("quality").value) || 0.95,
      });
      message(lang.done + " · JPEG");
    } catch (e) {
      if (!guard.failure(e)) message(lang.failure);
    }
  });
async function runBackgroundExport(total) {
  exporting = true;
  exportPaused = false;
  render();
  const shouldCancel = () => dialog.open || exportPaused;
  try {
    while (queue && queue.jobs.length) {
      if (shouldCancel()) {
        if (exportPaused) message(lang.exportPaused);
        return;
      }
      message(total - queue.jobs.length + 1 + " / " + total);
      const done = await exportOne(queue.jobs[0], queue.format, false, {
        cooperative: true,
        shouldCancel,
        quality: queue.quality || 0.95,
      });
      if (!done) {
        if (exportPaused) message(lang.exportPaused);
        return;
      }
      queue.jobs.shift();
      if (!queue.jobs.length) queue = null;
      showQueue();
      if (!persist()) return;
      if (!queue) break;
    }
    message(lang.done + " " + total);
  } catch (e) {
    if (!guard.failure(e))
      message(lang.failure + " " + (total - (queue?.jobs.length || 0)) + "/" + total);
  } finally {
    exporting = false;
    exportPaused = false;
    render();
  }
}
async function batch(resume) {
  if (exporting || busy || main.inert) return;
  if (queue && !resume && !confirm(lang.replace)) return;
  const next = resume
    ? queue
    : {
        format: $("format").value,
        quality: Number($("quality").value) || 0.95,
        destination: $("destination").value,
        jobs: photos.map(({ id, name, settings }) => ({
          id,
          name,
          settings: {
            ...settings,
            crop: settings.crop ? { ...settings.crop } : null,
            mask: settings.mask ? { ...settings.mask } : null,
            matching: settings.matching ? { ...settings.matching } : null,
          },
        })),
      };
  const source = next.destination === "source";
  let chosen = false;
  await task(async () => {
    chosen = await invoke("choose_output", {
      source,
      subfolder: next.destination !== "folder",
    });
  });
  if (!chosen || dialog.open) return;
  queue = next;
  const total = queue.jobs.length;
  showQueue();
  if (!persist()) return;
  void runBackgroundExport(total);
}
$("export").onclick = () => batch(false);
$("resume").onclick = () => batch(true);
$("pauseExport").onclick = () => {
  if (!exporting) return;
  exportPaused = true;
  showQueue();
};

let references = [];
function sample(settings) {
  const thumbnail = document.createElement("canvas");
  draw(thumbnail, preview, settings, luts, 200);
  const bytes = thumbnail
    .getContext("2d")
    .getImageData(0, 0, thumbnail.width, thumbnail.height).data;
  return { colors: profile(bytes), thumbnail };
}
function displayReferences() {
  $("refs").replaceChildren();
  for (const ref of references) {
    const row = document.createElement("div"),
      button = document.createElement("button"),
      img = document.createElement("img"),
      label = document.createElement("span"),
      remove = document.createElement("button");
    label.textContent = ref.name;
    img.src = ref.thumb;
    img.alt = "";
    button.title = lang.match + " · " + ref.name;
    button.className = "match";
    button.disabled = !preview;
    button.append(img, label);
    button.onclick = () =>
      task(async () => {
        const source = sample({
          ...defaults(),
          crop: current.settings.crop,
        }).colors;
        update({
          look: 0,
          matching: { source, target: ref.colors, name: ref.name },
        });
      });
    remove.textContent = "×";
    remove.title = lang.remove + " · " + ref.name;
    remove.setAttribute("aria-label", remove.title);
    remove.onclick = () =>
      task(async () => {
        try {
          await library.remove(ref.id);
          await refreshLibrary();
        } catch {
          message(lang.libraryError);
        }
      });
    row.append(button, remove);
    $("refs").append(row);
  }
}
async function refreshLibrary() {
  try {
    references = (await library.list()).reverse();
    displayReferences();
  } catch {
    message(lang.libraryError);
  }
}
$("addRef").onclick = () =>
  task(async () => {
    const { colors, thumbnail } = sample(current.settings);
    const thumb = thumbnail.toDataURL("image/jpeg", 0.87);
    if (references.length >= 300) return message(lang.fullLibrary);
    try {
      if (!references.some((r) => r.thumb === thumb)) {
        await library.save({
          thumb,
          colors,
          name: current.name
            .normalize("NFC")
            .replace(/\.[^.]+$/, "")
            .slice(0, 100),
        });
        await refreshLibrary();
      }
      message(lang.saved);
    } catch {
      message(lang.libraryError);
    }
  });
let lastPack, packTimer, splashHideTimer, lastStartupState;
function renderStartup(state) {
  if (!state) return;
  lastStartupState = state;
  const splash = $("startupSplash");
  if (!splash) return;
  const pct = Math.max(0, Math.min(100, Math.round(state.percent || 0)));
  const phaseText =
    state.customStatus || lang?.[state.phaseKey] || lang?.startupStarting || "";
  $("startupStatus").textContent = phaseText;
  $("startupPercent").textContent = pct + "%";
  $("startupFill").style.width = pct + "%";
  $("startupTrack").setAttribute("aria-valuenow", String(pct));
  clearTimeout(splashHideTimer);
  if (state.visible) {
    splash.hidden = false;
    splash.classList.remove("is-ready");
  } else if (state.done) {
    splash.classList.add("is-ready");
    splashHideTimer = setTimeout(() => {
      if (!lastStartupState?.visible) splash.hidden = true;
    }, 380);
  } else {
    splash.hidden = true;
    splash.classList.remove("is-ready");
  }
}
function renderPack(p) {
  if (!p) return;
  const labels = lang.packLabels;
  const active = ["loading","resuming","cached"].includes(p.stage);
  const percent = p.total ? Math.floor(p.done * 100 / p.total) : 0;
  const speed = p.speed > 0 ? " · " + (p.speed / 1048576).toFixed(1) + " MiB/s" : "";
  const text = active
    ? labels[p.stage] + " · " + labels[p.kind] + " " + percent + "%" + speed
    : labels[p.stage];
  for (const el of [$("packDialog"), $("packHeader")]) {
    el.hidden = el.id === "packDialog" ? p.kind !== "json" : p.kind === "json";
    el.textContent = text;
    if (active) {
      const bar=document.createElement("progress");
      bar.max=p.total;
      bar.value=p.done;
      bar.setAttribute("aria-label",labels[p.kind]);
      el.append(bar);
    }
  }
  if (p.kind === "json" && lastStartupState?.visible) {
    const mapped = active ? 76 + Math.round(percent * 0.22) : lastStartupState.percent;
    renderStartup({ ...lastStartupState, percent: mapped, customStatus: text });
  }
}
language(localStorage.language || "en");
if ($("startupDetails")) {
  $("startupDetails").onclick = () => guard?.showDetails();
}
if (window.__TAURI__.event?.listen) {
  await window.__TAURI__.event.listen("pack-progress", ({payload}) => {
    clearTimeout(packTimer);
    renderPack(lastPack=payload);
    if (["ready","modelsReady"].includes(payload.stage)) packTimer=setTimeout(()=>{
      lastPack=null;
      $("packHeader").hidden=true;
    },6000);
  }).catch(console.error);
}
guard = access({
  language: () => lang,
  initialize,
  busy: () => busy,
  onStartup: renderStartup,
});

bindHardware(invoke, () => lang, guard.failure);
