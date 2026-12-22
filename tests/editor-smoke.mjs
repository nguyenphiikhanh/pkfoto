// Optional Linux smoke test. Install playwright-core and @sparticuz/chromium as development tools.
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import browser from "@sparticuz/chromium";
import { chromium } from "playwright-core";
import { pack } from "../scripts/pack.mjs";
import assert from "node:assert/strict";
const server = createServer((req, res) => {
  const name = req.url === "/" ? "index.html" : req.url.slice(1);
  if (!/^\w+\.(?:js|mjs|css|html)$/.test(name)) {
    res.writeHead(404);
    res.end();
    return;
  }
  res.setHeader(
    "Content-Type",
    name.endsWith("css")
      ? "text/css"
      : name.endsWith("html")
        ? "text/html"
        : "text/javascript",
  );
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
  await page.click("#export");
  await page.waitForFunction(() => window.saves.length === 3);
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
