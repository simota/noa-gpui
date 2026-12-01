// The view state kept in the browser between visits, in the real Web build in headless
// Chromium (`App::autosave_view_state_in_browser`): what the user arranged comes back
// after a reload, each scene keeps its own, and `view-state=off` starts afresh.
//
//   ./apps/web/build.sh            # or a directory with the same files: NOA_WEB_DIST=...
//   node --test apps/web/tests/view-state.e2e.mjs
//
// Needs Playwright with its Chromium, as apps/web/tests/clipboard.e2e.mjs does. Widgets
// are found and clicked through the ARIA mirror, and their state is read from it.
import assert from "node:assert/strict";
import { createReadStream, existsSync, statSync } from "node:fs";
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
let server, browser, origin;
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
  origin = `http://localhost:${server.address().port}`;
  browser = await chromium.launch({ args: backend === "webgpu"
    // SwiftShader's Vulkan for WebGPU and for the page: under ANGLE's own SwiftShader
    // (the WebGL2 flags) presenting a WebGPU canvas drops the GPU instance, and the
    // device with it (docs/plans/webgpu-parity.md).
    ? ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan", "--use-vulkan=swiftshader"]
    : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
});

after(async () => {
  await browser?.close();
  server?.close();
  assert.deepEqual(errors, [], "the page threw");
});

/** A new browser profile (its own storage) with a page on it. */
async function visitor() {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  page.on("pageerror", error => errors.push(error.stack));
  return page;
}

async function open(page, query = "scene=catalog") {
  await page.goto(`${origin}/?${query}&backend=${backend}`);
  await page.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
}

/** The mirrored element of the widget with this role and accessible name. */
async function widget(page, role, name) {
  const id = await page.waitForFunction(
    ([role, name]) =>
      [...document.querySelectorAll(`[id^="noa-a11y-"][role="${role}"]`)].find(e => e.getAttribute("aria-label") === name)?.id,
    [role, name],
    { timeout: 30_000 },
  );
  return `#${await id.jsonValue()}`;
}

async function attribute(page, role, name, attribute) {
  const selector = await widget(page, role, name);
  return page.evaluate(([selector, attribute]) => document.querySelector(selector).getAttribute(attribute), [selector, attribute]);
}

/** Press the widget as assistive technology does: a click on its mirrored element. */
async function click(page, role, name) {
  const selector = await widget(page, role, name);
  await page.evaluate(selector => document.querySelector(selector).click(), selector);
}

async function eventually(read, expected, message) {
  let value;
  for (let i = 0; i < 50; i++) {
    value = await read();
    if (JSON.stringify(value) === JSON.stringify(expected)) return;
    await new Promise(done => setTimeout(done, 100));
  }
  assert.deepEqual(value, expected, message);
}

/** Choose the Appearance tab and open the Advanced group. */
async function arrange(page) {
  assert.equal(await attribute(page, "tab", "Appearance", "aria-selected"), "false");
  assert.equal(await attribute(page, "group", "Advanced", "aria-expanded"), "false");
  await click(page, "tab", "Appearance");
  await click(page, "group", "Advanced");
  await eventually(() => attribute(page, "tab", "Appearance", "aria-selected"), "true");
  await eventually(() => attribute(page, "group", "Advanced", "aria-expanded"), "true");
}

test("a tab chosen and a group opened come back after a reload", async () => {
  const page = await visitor();
  await open(page);
  await arrange(page);
  await page.reload();
  await page.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
  await eventually(() => attribute(page, "tab", "Appearance", "aria-selected"), "true", "the tab after a reload");
  assert.equal(await attribute(page, "tab", "General", "aria-selected"), "false");
  assert.equal(await attribute(page, "group", "Advanced", "aria-expanded"), "true", "the group after a reload");
  const saved = await page.evaluate(() => localStorage.getItem("noa-gpui-demo.catalog"));
  assert.match(saved, /^catalog\.tabs = selected:1$/m);
  await page.context().close();
});

test("the state is written when the tab is hidden, before the page is left", async () => {
  const page = await visitor();
  await open(page);
  await arrange(page);
  assert.equal(await page.evaluate(() => localStorage.getItem("noa-gpui-demo.catalog")), null, "nothing is written while the page shows");
  // Another tab comes to the front (headless Chromium keeps every page visible).
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    Object.defineProperty(document, "hidden", { value: true, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await eventually(() => page.evaluate(() => /^catalog\.tabs = selected:1$/m.test(localStorage.getItem("noa-gpui-demo.catalog") ?? "")), true);
  await page.context().close();
});

test("view-state=off starts afresh and leaves the kept state alone", async () => {
  const page = await visitor();
  await open(page);
  await arrange(page);
  await page.reload();
  await page.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
  await eventually(() => attribute(page, "tab", "Appearance", "aria-selected"), "true");
  const kept = await page.evaluate(() => localStorage.getItem("noa-gpui-demo.catalog"));

  await open(page, "scene=catalog&view-state=off");
  assert.equal(await attribute(page, "tab", "General", "aria-selected"), "true");
  assert.equal(await attribute(page, "group", "Advanced", "aria-expanded"), "false");
  await click(page, "tab", "About");
  await eventually(() => attribute(page, "tab", "About", "aria-selected"), "true");
  await page.reload();
  await page.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
  assert.equal(await page.evaluate(() => localStorage.getItem("noa-gpui-demo.catalog")), kept);
  await page.context().close();
});
