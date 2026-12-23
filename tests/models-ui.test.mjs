import assert from "node:assert/strict";
import { test } from "node:test";
import { bindHardware } from "../web/hardware.mjs";
import { en, vi } from "../web/text.mjs";
import { readFileSync } from "node:fs";

class Element {
  children = [];
  dataset = {};
  append(el) { this.children.push(el); }
  replaceChildren() { this.children = []; }
  showModal() { this.open = true; }
  querySelector(selector) {
    return this.children.flatMap(row => row.children).find(el =>
      selector === '[data-bytes="'+el.dataset.bytes+'"]');
  }
}
for (const locale of [en, vi]) {
  test(locale.portraitModels, async () => {
    const html = readFileSync("web/index.html","utf8");
    const elements = Object.fromEntries([...html.matchAll(/id="([^"]+)"/g)].map(m => [m[1],new Element()]));
    globalThis.document = {getElementById:id=>elements[id],createElement:()=>new Element(),documentElement:{lang:"en"}};
    let progress;
    globalThis.window = {__TAURI__:{event:{listen:async (_,listener)=>{ progress=listener; }}}};
    let canDownload = false;
    let complete;
    const rows = [{id:"face",size:100,status:"partial"},{id:"landmark",size:200,status:"missing"}];
    bindHardware(async (cmd,args) => {
      if (cmd !== "portrait_assets") return {};
      if (args.install) await new Promise(resolve=>{complete=resolve});
      return {rows,canDownload};
    },()=>locale,()=>false);
    elements.hardware.onclick();
    await new Promise(setImmediate);
    const button = elements.installModels;
    assert.equal(button.hidden,true);
    assert.equal(elements.modelNote.textContent,locale.modelAccess);
    canDownload = true;
    elements.refreshDevice.onclick();
    await new Promise(setImmediate);
    assert.equal(button.hidden,false);
    const pending = button.onclick();
    assert.equal(button.disabled,true);
    progress({payload:{kind:"onnx",total:200,done:110,stage:"loading"}});
    const values = elements.modelRows.children.map(row=>row.children[1]);
    assert.equal(values[0].textContent,locale.modelStates.partial);
    assert.match(values[1].textContent,/55%/);
    rows.forEach(row=>row.status="cached");
    complete();
    await pending;
    assert.equal(button.hidden,true);
    assert.equal(elements.modelRows.children[0].children[1].textContent,locale.modelStates.cached);
  });
}
