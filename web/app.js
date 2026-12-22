import * as locales from "./text.mjs";
import { defaults, adjust } from "./edit.mjs";
const $ = (id) => document.getElementById(id);
const { invoke } = window.__TAURI__.core;
const main = document.querySelector("main"),
  dialog = document.querySelector("dialog"),
  canvas = document.querySelector("canvas");
const keys = ["light", "contrast", "sat"];
let photos = [],
  current,
  preview,
  luts,
  lang,
  presets = JSON.parse(localStorage.presets || "[]"),
  busy = false,
  checking = false;
for (const key of keys) {
  $("sliders").insertAdjacentHTML(
    "beforeend",
    '<label for="' +
      key +
      '"><span data-t="' +
      key +
      '"></span><output id="' +
      key +
      'Value"></output></label><input type="range" id="' +
      key +
      '" min="-100" max="100" value="0">',
  );
  $(key).oninput = () => {
    current.settings[key] = +$(key).value;
    render();
  };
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
  $("language").value = code;
  document
    .querySelectorAll("[data-t]")
    .forEach((el) => (el.textContent = lang[el.dataset.t]));
  options();
}
language(localStorage.language || "en");
$("language").onchange = () =>
  language((localStorage.language = $("language").value));
function render() {
  const settings = current?.settings || defaults();
  $("look").selectedIndex = settings.look;
  for (const k of keys) $(k + "Value").value = $(k).value = settings[k];
  for (const el of document.querySelectorAll(
    "aside input,aside select,aside button",
  ))
    el.disabled = !current;
  canvas.hidden = !preview;
  $("empty").hidden = !!current;
  if (preview) draw(canvas, preview, settings, 1500);
}
function draw(target, img, s, max = Infinity) {
  const scale = Math.min(
    1,
    max / Math.max(img.naturalWidth, img.naturalHeight),
  );
  target.width = Math.max(1, Math.round(img.naturalWidth * scale));
  target.height = Math.max(1, Math.round(img.naturalHeight * scale));
  const ctx = target.getContext("2d", { willReadFrequently: true });
  ctx.fillStyle = "white";
  ctx.fillRect(0, 0, target.width, target.height);
  ctx.drawImage(img, 0, 0, target.width, target.height);
  const pixels = ctx.getImageData(0, 0, target.width, target.height);
  adjust(pixels.data, s, luts[s.look]);
  ctx.putImageData(pixels, 0, 0);
}
async function load(file) {
  const img = new Image(),
    url = URL.createObjectURL(file);
  try {
    img.src = url;
    await img.decode();
    return img;
  } finally {
    URL.revokeObjectURL(url);
  }
}
async function select(photo) {
  current = photo;
  preview = null;
  render();
  $("status").textContent = "";
  for (const p of photos) p.button.classList.toggle("active", p === photo);
  if (!photo) return;
  try {
    const img = await load(photo.file);
    if (current === photo) {
      preview = img;
      render();
    }
  } catch {
    if (current === photo) $("status").textContent = lang.bad;
  }
}
$("add").onclick = $("empty").onclick = () => $("files").click();
$("files").onchange = () => {
  const start = photos.length;
  for (const file of $("files").files) {
    const button = document.createElement("button"),
      photo = { file, button, settings: defaults() };
    button.textContent = file.name;
    button.onclick = () => select(photo);
    photos.push(photo);
    $("list").append(button);
  }
  $("files").value = "";
  if (photos[start]) select(photos[start]);
};
$("clear").onclick = () => {
  if (confirm(lang.confirm)) {
    photos = [];
    $("list").replaceChildren();
    select(null);
  }
};
$("look").onchange = () => {
  current.settings.look = $("look").selectedIndex;
  render();
};
$("apply").onclick = () => {
  for (const photo of photos) photo.settings = { ...current.settings };
};
$("reset").onclick = () => {
  current.settings = defaults();
  render();
};
$("save").onclick = () => {
  presets.push({ ...current.settings });
  localStorage.presets = JSON.stringify(presets);
  options();
  $("presets").selectedIndex = presets.length;
};
$("presets").onchange = () => {
  if ($("presets").value) {
    current.settings = { ...presets[$("presets").value] };
    render();
  }
};
$("remove").onclick = () => {
  if ($("presets").value) {
    presets.splice(+$("presets").value, 1);
    localStorage.presets = JSON.stringify(presets);
    options();
  }
};
$("export").onclick = async () => {
  busy = true;
  main.inert = true;
  let count = 0;
  try {
    if (!(await invoke("choose_output"))) return;
    for (const { file, settings } of photos) {
      $("status").textContent = count + 1 + " / " + photos.length;
      const out = document.createElement("canvas");
      draw(out, await load(file), settings);
      const blob = await new Promise((resolve) =>
        out.toBlob(resolve, "image/jpeg", 0.95),
      );
      out.width = 0;
      const name = Array.from(
        new TextEncoder().encode(file.name.replace(/\.[^.]+$/, "")),
        (b) => b.toString(16).padStart(2, "0"),
      ).join("");
      await invoke("export", await blob.arrayBuffer(), {
        headers: { "x-name": name },
      });
      count++;
    }
    $("status").textContent = lang.done + " " + count;
  } catch {
    $("status").textContent = lang.failure + " " + count + "/" + photos.length;
  } finally {
    busy = false;
    main.inert = dialog.open;
  }
};
dialog.oncancel = (e) => e.preventDefault();
function gate(text, action) {
  main.inert = true;
  if (!dialog.open) dialog.showModal();
  $("notice").textContent = lang[text];
  $("action").hidden = !action;
  if (action) {
    $("action").textContent = lang[action];
    $("action").onclick = () => start(action === "install");
  }
}
async function start(install = false, periodic = false) {
  if (checking || busy) return;
  checking = true;
  try {
    if (!periodic) gate("wait");
    if (install || periodic) {
      if (await invoke("check_version", { install }))
        return gate("update", "install");
      if (periodic) return;
    }
    const result = await invoke("initialize");
    if (!result) return gate("update", "install");
    luts = JSON.parse(result);
    render();
    dialog.close();
    main.inert = false;
  } catch {
    gate("error", "retry");
  } finally {
    checking = false;
  }
}
start();
setInterval(() => {
  if (!dialog.open) start(false, true);
}, 900000);
