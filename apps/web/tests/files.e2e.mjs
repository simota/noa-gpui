// Opening and saving files in the real Web build, in headless Chromium: the data
// grid's Export CSV… downloads the grid, Import CSV… reads a file chosen in the
// browser's file chooser (`FileTransfer`, crates/ui-platform/src/web_files.rs), and
// File › Export as PDF… downloads the window as a PDF.
//
//   ./apps/web/build.sh            # or a directory with the same files: NOA_WEB_DIST=...
//   node --test apps/web/tests/files.e2e.mjs
//
// Needs Playwright with its Chromium, as apps/web/tests/clipboard.e2e.mjs does. Buttons
// are found and focused through the ARIA mirror and pressed with the keyboard, as a
// user does: the browser shows its file chooser only after a user's key or click.
import assert from "node:assert/strict";
import { createReadStream, existsSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { extname, join, resolve } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
let chromium;
try {
  ({ chromium } = require("playwright"));
} catch {
  throw new Error("this test needs Playwright: npm install playwright && npx playwright install chromium");
}

const here = fileURLToPath(new URL(".", import.meta.url));
const dist = resolve(process.env.NOA_WEB_DIST || join(here, "../dist"));
const backend = process.env.NOA_WEB_BACKEND || "webgl2";
assert.ok(existsSync(join(dist, `${backend}.js`)), `no ${backend} build in ${dist}: run ./apps/web/build.sh`);

const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".otf": "font/otf" };
let server, browser, app;
const errors = [];

before(async () => {
  server = createServer((request, response) => {
    let path = join(dist, decodeURIComponent(new URL(request.url, "http://x").pathname));
    if (existsSync(path) && statSync(path).isDirectory()) path = join(path, "index.html");
    if (!path.startsWith(dist) || !existsSync(path)) {
      response.writeHead(404);
      return response.end();
    }
    response.writeHead(200, { "content-type": types[extname(path)] || "application/octet-stream" });
    createReadStream(path).pipe(response);
  });
  await new Promise(done => server.listen(0, "127.0.0.1", done));
  const origin = `http://localhost:${server.address().port}`;
  browser = await chromium.launch({ args: backend === "webgpu"
    // SwiftShader's Vulkan for WebGPU and for the page: under ANGLE's own SwiftShader
    // (the WebGL2 flags) presenting a WebGPU canvas drops the GPU instance, and the
    // device with it (docs/plans/webgpu-parity.md).
    ? ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan", "--use-vulkan=swiftshader"]
    : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true });
  app = await context.newPage();
  app.on("pageerror", error => errors.push(error.stack));
  await app.goto(`${origin}/?scene=catalog&backend=${backend}`);
  await app.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
});

after(async () => {
  await browser?.close();
  server?.close();
  assert.deepEqual(errors, [], "the page threw");
});

/** The mirrored element of the widget with this role and accessible name. */
async function widget(role, name) {
  const id = await app.waitForFunction(
    ([role, name]) =>
      [...document.querySelectorAll(`[id^="noa-a11y-"][role="${role}"]`)].find(e => e.getAttribute("aria-label") === name)?.id,
    [role, name],
    { timeout: 30_000 },
  );
  return `#${await id.jsonValue()}`;
}

/** Give the widget keyboard focus through the mirror, then press it with the keyboard. */
async function press(role, name) {
  const selector = await widget(role, name);
  await app.evaluate(selector => document.querySelector(selector).focus(), selector);
  await app.waitForFunction(
    selector => document.activeElement.getAttribute("aria-activedescendant") === document.querySelector(selector).id,
    selector,
    { timeout: 10_000 },
  );
  await app.keyboard.press("Space");
}

/** The first rows of the data grid, as the mirror names them. */
async function rows(count) {
  const grid = await widget("table", "Figures by region");
  return app.evaluate(
    ([selector, count]) =>
      [...document.querySelector(selector).querySelectorAll("[role=row]")].slice(0, count).map(r => r.getAttribute("aria-label")),
    [grid, count],
  );
}

async function eventually(read, expected, message) {
  let value;
  for (let i = 0; i < 50; i++) {
    value = await read();
    if (JSON.stringify(value) === JSON.stringify(expected)) return;
    await app.waitForTimeout(100);
  }
  assert.deepEqual(value, expected, message);
}

/** Whether a label in the mirror shows `text`. */
async function shows(text) {
  return app.evaluate(
    text => [...document.querySelectorAll('[id^="noa-a11y-"]')].some(e => e.getAttribute("aria-label") === text || e.textContent === text),
    text,
  );
}

test("Export CSV… downloads the grid as figures.csv", async () => {
  const download = app.waitForEvent("download", { timeout: 30_000 });
  await press("button", "Export CSV…");
  const file = await download;
  assert.equal(file.suggestedFilename(), "figures.csv");
  const csv = readFileSync(await file.path(), "utf8");
  assert.match(csv, /^Region,Jan,Feb,Mar,Apr,May,Jun\nNorth,120,173,226,279,332,385\n/);
  assert.equal(csv.trimEnd().split("\n").length, 9, "a header and eight regions");
  await eventually(() => shows("exported 8 rows to figures.csv"), true, "the status says where it went");
});

test("Import CSV… reads the file chosen in the browser's chooser into the grid", async () => {
  const chooser = app.waitForEvent("filechooser", { timeout: 30_000 });
  await press("button", "Import CSV…");
  const files = await chooser;
  assert.equal(files.isMultiple(), false);
  assert.equal(await files.element().getAttribute("accept"), ".csv,.tsv,.txt");
  await files.setFiles({
    name: "spreadsheet.csv",
    mimeType: "text/csv",
    // With the byte order mark spreadsheet software writes, and a quoted comma.
    buffer: Buffer.from("﻿Region,Jan,Feb,Mar,Apr,May,Jun\n\"North, upper\",1,2,3,4,5,6\nSouth,7,8,9,10,11,12\n"),
  });
  await eventually(() => rows(2), ["North, upper, 1, 2, 3, 4, 5, 6", "South, 7, 8, 9, 10, 11, 12"]);
  await eventually(() => shows("imported 2 regions from spreadsheet.csv"), true, "the status names the file");
  // The chooser's input is gone once it has answered.
  await eventually(() => app.evaluate(() => document.querySelectorAll("input[type=file]").length), 0);
});

test("files still being read when another chooser opens are imported all the same", async () => {
  await app.evaluate(() => {
    const read = File.prototype.arrayBuffer;
    File.prototype.arrayBuffer = async function () {
      if (this.name === "slow.csv") await new Promise(done => (window.readSlowFile = done));
      return read.call(this);
    };
  });
  const csv = value => Buffer.from(`Region,Jan,Feb,Mar,Apr,May,Jun\nNorth,${value},2,3,4,5,6\n`);
  const first = app.waitForEvent("filechooser", { timeout: 30_000 });
  await press("button", "Import CSV…");
  await (await first).setFiles({ name: "slow.csv", mimeType: "text/csv", buffer: csv(1) });
  await app.waitForFunction(() => window.readSlowFile);
  const second = app.waitForEvent("filechooser", { timeout: 30_000 });
  await press("button", "Import CSV…");
  const chooser = await second;
  await app.evaluate(() => window.readSlowFile());
  await eventually(() => shows("imported 1 regions from slow.csv"), true);
  await eventually(() => rows(1), ["North, 1, 2, 3, 4, 5, 6"]);
  await chooser.setFiles({ name: "next.csv", mimeType: "text/csv", buffer: csv(9) });
  await eventually(() => rows(1), ["North, 9, 2, 3, 4, 5, 6"]);
  await eventually(() => app.evaluate(() => document.querySelectorAll("input[type=file]").length), 0);
});

test("a file the grid cannot show leaves it as it was", async () => {
  const before = await rows(2);
  const chooser = app.waitForEvent("filechooser", { timeout: 30_000 });
  await press("button", "Import CSV…");
  await (await chooser).setFiles({ name: "empty.csv", mimeType: "text/csv", buffer: Buffer.from("Region,Jan\n") });
  await eventually(() => shows("could not import empty.csv: the file has no rows"), true);
  assert.deepEqual(await rows(2), before);
});

test("Export as PDF… (the command key with P) downloads the window as a PDF", async () => {
  const command = process.platform === "darwin" ? "Meta" : "Control";
  const download = app.waitForEvent("download", { timeout: 30_000 });
  await app.keyboard.press(`${command}+P`);
  const file = await download;
  assert.equal(file.suggestedFilename(), "catalog.pdf");
  const pdf = readFileSync(await file.path(), "latin1");
  assert.match(pdf, /^%PDF-/);
  assert.match(pdf, /\/MediaBox \[0 0 1280 800\]/, "the window's size");
  assert.match(pdf.trimEnd(), /%%EOF$/);
  await eventually(() => shows("Saved the window as catalog.pdf"), true, "a toast says so");
});
