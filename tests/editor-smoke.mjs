// Optional Linux smoke test. Install playwright-core and @sparticuz/chromium as development tools.
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import browser from "@sparticuz/chromium";
import { chromium } from "playwright-core";
import { pack } from "../scripts/pack.mjs";
import assert from "node:assert/strict";
const server = createServer((req, res) => {
  const name = req.url === "/" ? "index.html" : req.url.slice(1);
  if (!/^[\w/-]+\.(?:js|mjs|css|html|png|jpg|svg|woff2)$/.test(name) || name.includes("..")) {
    res.writeHead(404);
    res.end();
    return;
  }
  const types = {
    css: "text/css",
    html: "text/html",
    js: "text/javascript",
    mjs: "text/javascript",
    png: "image/png",
    jpg: "image/jpeg",
    svg: "image/svg+xml",
    woff2: "font/woff2",
  };
  const ext = name.slice(name.lastIndexOf(".") + 1);
  res.setHeader("Content-Type", types[ext] || "application/octet-stream");
  res.end(readFileSync("web/" + name));
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
let b;
try {
  b = await chromium.launch({
    args: browser.args,
    executablePath: await browser.executablePath(),
  });
  const page = await b.newPage({ viewport: { width: 1230, height: 800 } });
  page.setDefaultTimeout(4500);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.addInitScript(
    ({ pack, image }) => {
      window.saves = [];
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, data, opts) => {
            if (cmd === "check_version") return window.blocked || false;
            if (cmd === "hardware_snapshot") {
              window.probes = (window.probes || 0) + 1;
              return {
                threads: 8,
                memory: { available: 4294967296, total: 8589934592 },
                adapters:
                  window.probes === 1
                    ? [
                        {
                          name: "Test GPU",
                          kind: "integrated",
                          dedicated: 0,
                          shared: 4294967296,
                          local: { remaining: 0 },
                        },
                        {
                          name: "GPU 2",
                          kind: "discrete",
                          dedicated: 1073741824,
                          shared: 4294967296,
                          local: null,
                        },
                      ]
                    : [],
                profiles: [
                  {
                    workload: "interactive_preview",
                    backend: window.probes === 1 ? "directml" : "cpu",
                    precision: window.probes === 1 ? "fp16" : "fp32",
                    memory_budget_bytes: 536870912,
                    tile_size: 512,
                    max_concurrency: 1,
                  },
                ],
              };
            }
            if (cmd === "initialize") return pack;
            if (cmd === "authorize") {
              if (localStorage.licensed) return window.ttl || 900000;
              if (!data.key) throw "required";
              if (data.key !== "test-key") throw "bound";
              localStorage.licensed = "yes";
              return 900000;
            }
            if (cmd === "choose_images")
              return [
                { id: "first", name: "ảnh.png" },
                { id: "second", name: "test.jpg" },
              ];
            if (cmd === "read_image")
              return Uint8Array.from(atob(image), (s) => s.charCodeAt(0))
                .buffer;
            if (cmd === "choose_output") {
              window.target = data;
              return true;
            }
            if (cmd === "clear_images") return;
            if (cmd === "export") {
              if (opts.headers["x-face-mau"] === "1")
                window.face = opts.headers["x-source"];
              if (window.interrupt && window.saves.length === 1) throw "io";
              if (window.slowExport)
                await new Promise((resolve) => setTimeout(resolve, 80));
              window.saves.push([
                new Uint8Array(data)[0],
                opts.headers["x-source"],
                opts.headers["x-format"],
              ]);
              return;
            }
            throw Error(cmd);
          },
        },
      };
    },
    { pack, image: readFileSync("scripts/logo.png", "base64") },
  );
  await page.goto("http://127.0.0.1:" + server.address().port);
  await page.waitForSelector("#key");
  assert.ok(await page.locator("main").evaluate((m) => m.inert));
  await page.selectOption("#dialogLanguage", "vi");
  await page.fill("#key", "bad");
  await page.press("#key", "Enter");
  await page.waitForFunction(() =>
    document.querySelector("#notice").textContent.includes("máy khác"),
  );
  await page.fill("#key", "test-key");
  await page.press("#key", "Enter");
  await page.waitForSelector("main:not([inert])");
  assert.equal(await page.textContent("#add"), "Thêm ảnh");
  assert.equal(await page.evaluate(() => window.probes), undefined);
  await page.click("#hardware");
  await page.waitForSelector("#deviceStats dl");
  assert.match(await page.textContent("#deviceStats"), /Test GPU/);
  assert.match(await page.textContent("#deviceStats"), /0 MiB/);
  assert.match(await page.textContent("#deviceStats"), /Chưa có dữ liệu/);
  assert.match(await page.textContent("#deviceStats"), /DirectML FP16/);
  await page.click("#refreshDevice");
  await page.waitForFunction(() =>
    document
      .querySelector("#deviceStats")
      .textContent.includes("Không tìm thấy GPU"),
  );
  await page.click("#closeDevice");
  await page.click("#add");
  await page.waitForFunction(
    () => document.querySelector("canvas").width === 1024,
  );
  async function drag(tool) {
    await page.click("#" + tool);
    const box = await page.locator("canvas").boundingBox();
    await page.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.25);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 0.75, box.y + box.height * 0.75, {
      steps: 4,
    });
    await page.mouse.up();
  }
  await drag("crop");
  await page.waitForFunction(
    () => Math.abs(document.querySelector("canvas").width - 512) < 5,
  );
  await page.click("#undo");
  await page.waitForFunction(
    () => document.querySelector("canvas").width === 1024,
  );
  await page.click("#redo");
  await drag("mask");
  await page.waitForSelector("#unmask");
  await page.selectOption("#look", { index: 1 });
  await page.setViewportSize({ width: 900, height: 620 });
  assert.ok(
    await page
      .locator("#reset")
      .evaluate((button) => button.scrollWidth <= button.clientWidth),
  );
  await page.click("#addRef");
  await page.waitForSelector("#refs img");
  await page.click("#save");
  await page.click("#apply");
  await page.selectOption("#format", "png");
  await page.selectOption("#destination", "source");
  await page.evaluate(() => (window.interrupt = true));
  await page.click("#export");
  await page.waitForFunction(() =>
    document.querySelector("#resume").textContent.includes("1"),
  );
  assert.deepEqual(await page.evaluate(() => window.target), {
    source: true,
    subfolder: true,
  });
  assert.deepEqual(await page.evaluate(() => window.saves), [
    [137, "first", "png"],
  ]);
  await page.reload();
  await page.waitForSelector("main:not([inert])");
  await page.waitForSelector("#unmask");
  assert.equal(await page.locator("#presets option").count(), 2);
  await page.click("#resume");
  await page.waitForFunction(() => window.saves.length === 1);
  assert.deepEqual(await page.evaluate(() => window.saves), [
    [137, "second", "png"],
  ]);
  await page.evaluate(() => (window.slowExport = true));
  await page.click("#export");
  await page.waitForSelector("#pauseExport:not([hidden])");
  assert.equal(
    await page.locator("main").evaluate((m) => m.inert),
    false,
  );
  await page.locator("#light").fill("10");
  await page.waitForFunction(() => window.saves.length === 3);
  await page.evaluate(() => (window.slowExport = false));
  assert.deepEqual(await page.evaluate(() => window.saves.slice(1)), [
    [255, "first", "jpg"],
    [255, "second", "jpg"],
  ]);
  await page.click("#refs .match");
  assert.equal(
    await page.locator("#look").evaluate((el) => el.selectedIndex),
    4,
  );
  await page.click("#refs button:last-child");
  await page.waitForSelector("#refs img", { state: "detached" });
  assert.equal(
    await page.locator("#look").evaluate((el) => el.selectedIndex),
    4,
  );
  await page.click("#face");
  await page.waitForFunction(() => window.saves.length === 4);
  assert.equal(await page.evaluate(() => window.face), "first");
  assert.deepEqual(await page.evaluate(() => window.saves.at(-1)), [
    255,
    "first",
    "jpg",
  ]);
  await page.addInitScript(() => (window.ttl = 500));
  await page.reload();
  await page.waitForSelector("main:not([inert])");
  await page.waitForSelector("#key");
  assert.ok(await page.locator("main").evaluate((m) => m.inert));
  await page.addInitScript(() => (window.blocked = true));
  await page.reload();
  await page.waitForSelector("dialog[open] #action");
  assert.ok(await page.locator("main").evaluate((m) => m.inert));
  assert.deepEqual(errors, []);
  console.log("Editor smoke passed");
} finally {
  await b?.close();
  server.close();
}
