import { bindHardware } from "./hardware.mjs";
import { profile, library } from "./references.mjs";
import * as locales from "./text.mjs";
import { defaults, draw, drawAsync, mutate, move, region, full } from "./edit.mjs";
import { access } from "./access.mjs";
import { createScheduler } from "./scheduler.mjs";
const $ = (id) => document.getElementById(id);
const { invoke } = window.__TAURI__.core;
const main = document.querySelector("main"),
  dialog = document.getElementById("notice").closest("dialog"),
  canvas = document.querySelector("canvas");
const sliders = ["light", "contrast", "sat"];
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
      (_, i) => new Option(lang.presets + " " + (i + 1), String(i)),
    ),
  );
}
function language(code) {
  lang = locales[code] || locales.en;
  document.documentElement.lang = code;
  $("dialogLanguage").value = $("language").value = code;
  document
    .querySelectorAll("[data-t]")
    .forEach((el) => (el.textContent = lang[el.dataset.t]));
  options();
  showQueue();
  tool(mode);
  guard?.refresh();
  displayReferences();
}
$("language").onchange = $("dialogLanguage").onchange = (e) =>
  language((localStorage.language = e.target.value));

function render() {
  const s = current?.settings || defaults();
  $("matching").textContent = s.matching?.name || "";
  $("look").selectedIndex = s.matching ? 4 : s.look;
  $("addRef").disabled = !preview;
  for (const button of $("refs").querySelectorAll(".match"))
    button.disabled = !preview;
  for (const key of sliders) $(key + "Value").value = $(key).value = s[key];
  for (const el of document.querySelectorAll(
    "aside input,aside select,aside button,#tools button",
  ))
    el.disabled = !current;
  $("face").disabled = !preview || exporting;
  $("clear").disabled = !photos.length || exporting;
  $("export").disabled = !current || exporting;
  $("resume").disabled = exporting;
  $("format").disabled = !current || exporting;
  $("destination").disabled = !current || exporting;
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
    scheduler.schedulePreview(rev, () => {
      if (current !== targetPhoto || preview !== targetPreview) return;
      try {
        draw(canvas, targetPreview, settingsSnapshot, luts, 1500, opaque);
      } catch {
        message(lang.bad);
      }
    });
  } else {
    scheduler.cancelPreview();
  }
}
function update(changes, merge = false) {
  mutate(current, { ...current.settings, ...changes }, merge);
  render();
  persist();
}
for (const key of sliders) {
  const input = document.createElement("input"),
    label = document.createElement("label"),
    output = document.createElement("output"),
    name = document.createElement("span");
  name.dataset.t = key;
  input.type = "range";
  input.min = -100;
  input.max = 100;
  input.id = key;
  label.htmlFor = key;
  output.id = key + "Value";
  label.append(name, output);
  $("sliders").append(label, input);
  input.oninput = () => {
    update({ [key]: +input.value }, slider === key);
    slider = key;
  };
  input.onchange = input.onblur = () => {
    slider = null;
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
window.addEventListener("keydown", (e) => {
  if (main.inert || !current) return;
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
  presets.push({ ...current.settings });
  localStorage.presets = JSON.stringify(presets);
  options();
  $("presets").selectedIndex = presets.length;
};
$("presets").onchange = () => {
  if ($("presets").value)
    update({ ...defaults(), ...presets[$("presets").value] });
};
$("remove").onclick = () => {
  if (!$("presets").value) return;
  presets.splice(+$("presets").value, 1);
  localStorage.presets = JSON.stringify(presets);
  options();
};

async function exportOne(
  { id, name, settings },
  format,
  face = false,
  { cooperative = false, shouldCancel = () => false } = {},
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
      out.toBlob(resolve, jpeg ? "image/jpeg" : "image/png", 0.95),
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
      await exportOne(current, "jpg", true);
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
language(localStorage.language || "en");
guard = access({ language: () => lang, initialize, busy: () => busy });

bindHardware(invoke, () => lang, guard.failure);
