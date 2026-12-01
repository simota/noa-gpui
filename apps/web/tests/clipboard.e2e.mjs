// The OS clipboard in the real Web build, in headless Chromium (docs/plans/web-clipboard.md).
//
//   ./apps/web/build.sh            # or a directory with the same files: NOA_WEB_DIST=...
//   node --test apps/web/tests/clipboard.e2e.mjs
//
// Needs Playwright with its Chromium (`npm install playwright && npx playwright install
// chromium`, or a global install on NODE_PATH). NOA_WEB_BACKEND picks the build
// (default webgl2; both run on SwiftShader without a GPU, and run.sh runs both). Keys are pressed as a user
// presses them; the clipboard is read and written from a second page, which stands for
// another application. Widgets are found and focused through the ARIA mirror
// (`web_aria`), and their text is read from it. Any error the page throws fails the run.
//
// Copies reach the clipboard two ways, and each is checked alone as well: the `copy` /
// `cut` event of the key (the only way outside a secure context, where pages have no
// `navigator.clipboard`), and `navigator.clipboard.writeText`.
import assert from "node:assert/strict";
import { createReadStream, existsSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { extname, join, resolve } from "node:path";
import { after, before, describe, test } from "node:test";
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
const command = process.platform === "darwin" ? "Meta" : "Control";
let server, browser, context, origin, outside;
const errors = [];

before(async () => {
  server = createServer((request, response) => {
    if (request.url === "/outside") {
      response.writeHead(200, { "content-type": "text/html" });
      return response.end("<!doctype html><title>Another application</title>");
    }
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
  // localhost is a secure context, where pages may use navigator.clipboard.
  origin = `http://localhost:${server.address().port}`;
  browser = await chromium.launch({ args: backend === "webgpu"
    // SwiftShader's Vulkan for WebGPU and for the page: under ANGLE's own SwiftShader
    // (the WebGL2 flags) presenting a WebGPU canvas drops the GPU instance, and the
    // device with it (docs/plans/webgpu-parity.md).
    ? ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan", "--use-vulkan=swiftshader"]
    : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin });
  outside = await context.newPage();
  await outside.goto(`${origin}/outside`);
});

after(async () => {
  await browser?.close();
  server?.close();
  assert.deepEqual(errors, [], "the page threw");
});

/** The catalog in a new page. `prepare` runs in the page before the app starts. */
async function open(prepare) {
  const page = await context.newPage();
  page.on("pageerror", error => errors.push(error.stack));
  if (prepare) await page.addInitScript(prepare);
  await page.goto(`${origin}/?scene=catalog&backend=${backend}`);
  await page.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
  return page;
}

async function setClipboard(app, text) {
  await outside.evaluate(text => navigator.clipboard.writeText(text), text);
  await app.bringToFront();
}

async function clipboard() {
  return outside.evaluate(() => navigator.clipboard.readText());
}

/** The mirrored element of the widget with this role and accessible name. */
async function widget(app, role, name) {
  const id = await app.waitForFunction(
    ([role, name]) =>
      [...document.querySelectorAll(`[id^="noa-a11y-"][role="${role}"]`)].find(e => e.getAttribute("aria-label") === name)?.id,
    [role, name],
    { timeout: 30_000 },
  );
  return `#${await id.jsonValue()}`;
}

/** Give the widget keyboard focus, as assistive technology does. */
async function focus(app, selector) {
  await app.evaluate(selector => document.querySelector(selector).focus(), selector);
  // The focus action runs on a later frame. Then the canvas names the widget as its
  // active descendant, or the IME text area has focus and the widget's name.
  await app.waitForFunction(
    selector => {
      const element = document.querySelector(selector);
      const active = document.activeElement;
      return active.tagName === "TEXTAREA"
        ? active.getAttribute("aria-label") === element.getAttribute("aria-label")
        : active.getAttribute("aria-activedescendant") === element.id;
    },
    selector,
    { timeout: 10_000 },
  );
}

/** The text the mirror shows for an element: a text field's value. */
async function text(app, selector) {
  return app.evaluate(selector => {
    const element = document.querySelector(selector);
    return [...element.childNodes].filter(n => n.nodeType === Node.TEXT_NODE).map(n => n.textContent).join("");
  }, selector);
}

/** The first rows of a table, as the mirror names them: their cells, comma-separated. */
async function rows(app, selector, count) {
  return app.evaluate(
    ([selector, count]) =>
      [...document.querySelector(selector).querySelectorAll("[role=row]")].slice(0, count).map(r => r.getAttribute("aria-label")),
    [selector, count],
  );
}

async function eventually(app, read, expected, message) {
  let value;
  for (let i = 0; i < 50; i++) {
    value = await read();
    if (JSON.stringify(value) === JSON.stringify(expected)) return;
    await app.waitForTimeout(100);
  }
  assert.deepEqual(value, expected, message);
}

async function activeElement(app) {
  return app.evaluate(() => document.activeElement.tagName);
}

/** Copy and cut in a text field, then in the data grid (the canvas path). */
async function copies(app) {
  const field = await widget(app, "textbox", "Sample text");
  await focus(app, field);
  // Nothing to copy (an empty field): the clipboard keeps what it held, as on the desktop.
  await setClipboard(app, "kept");
  await app.keyboard.press(`${command}+C`);
  await app.waitForTimeout(300);
  assert.equal(await clipboard(), "kept", "a copy of nothing");

  await app.keyboard.type("copy me");
  await app.keyboard.press(`${command}+A`);
  await setClipboard(app, "older");
  await app.keyboard.press(`${command}+C`);
  await eventually(app, clipboard, "copy me", "copy in a text field");
  // The mirror follows the field a frame or two later (about 90 ms each for the
  // WebGPU build on SwiftShader).
  await eventually(app, () => text(app, field), "copy me", "copy leaves the text");

  await app.keyboard.press("End");
  await app.keyboard.type(" and cut");
  await app.keyboard.press(`${command}+A`);
  await app.keyboard.press(`${command}+X`);
  await eventually(app, clipboard, "copy me and cut", "cut in a text field");
  await eventually(app, () => text(app, field), "", "cut removes the text");
  // Other shortcuts still reach the field.
  await app.keyboard.press(`${command}+Z`);
  await eventually(app, () => text(app, field), "copy me and cut", "undo after cut");

  const grid = await widget(app, "table", "Figures by region");
  await focus(app, grid);
  assert.equal(await activeElement(app), "CANVAS");
  await app.keyboard.press("ArrowDown");
  await app.keyboard.press("ArrowRight");
  await app.keyboard.press("Shift+ArrowDown");
  await app.keyboard.press("Shift+ArrowRight");
  await setClipboard(app, "older");
  await app.keyboard.press(`${command}+C`);
  // North and South, January and February.
  await eventually(app, clipboard, "120\t173\n157\t210", "copy in the data grid");
  assert.equal(await activeElement(app), "CANVAS", "the canvas has focus again");
}

describe("pasting", () => {
  let app;
  before(async () => {
    app = await open();
  });

  test("text copied in another application is pasted into a text field", async () => {
    const field = await widget(app, "textbox", "Sample text");
    await focus(app, field);
    await setClipboard(app, "Pasted from outside, 日本語");
    await app.keyboard.press(`${command}+V`);
    await eventually(app, () => text(app, field), "Pasted from outside, 日本語");
    // Typing goes on after the paste.
    await app.keyboard.type("!");
    await eventually(app, () => text(app, field), "Pasted from outside, 日本語!");
  });

  test("the shifted shortcuts the terminal uses reach the clipboard too", async () => {
    // Ctrl+Shift+C / V are the terminal's clipboard keys where Ctrl+C / V belong to
    // the program; a text field takes them as copy and paste too.
    const field = await widget(app, "textbox", "Sample text");
    await focus(app, field);
    await app.keyboard.press(`${command}+A`);
    await setClipboard(app, "shifted paste");
    await app.keyboard.press(`${command}+Shift+V`);
    await eventually(app, () => text(app, field), "shifted paste");
    await app.keyboard.press(`${command}+A`);
    await setClipboard(app, "older");
    await app.keyboard.press(`${command}+Shift+C`);
    await eventually(app, clipboard, "shifted paste", "shifted copy");
  });

  test("cells copied in a spreadsheet are pasted into the data grid", async () => {
    const grid = await widget(app, "table", "Figures by region");
    await focus(app, grid);
    assert.equal(await activeElement(app), "CANVAS");
    await app.keyboard.press("ArrowDown");
    await app.keyboard.press("ArrowRight");
    await setClipboard(app, "1\t2\n3\t4\n");
    await app.keyboard.press(`${command}+V`);
    await eventually(app, () => rows(app, grid, 3), [
      "North, 1, 2, 226, 279, 332, 385",
      "South, 3, 4, 263, 316, 369, 422",
      "East, 194, 247, 300, 353, 406, 459",
    ]);
    // Keys after the paste still reach the grid: the pasted cells are selected, and
    // the arrow moves the selection to East, February.
    assert.equal(await activeElement(app), "CANVAS", "the canvas has focus again");
    await app.keyboard.press("ArrowDown");
    await app.keyboard.press(`${command}+C`);
    await eventually(app, clipboard, "247", "copy after the paste");
    // Undo takes the paste back.
    await app.keyboard.press(`${command}+Z`);
    await eventually(app, () => rows(app, grid, 2), [
      "North, 120, 173, 226, 279, 332, 385",
      "South, 157, 210, 263, 316, 369, 422",
    ]);
  });
});

test("copies reach the clipboard", async () => {
  await copies(await open());
});

test("copies reach the clipboard through the copy and cut events alone", async () => {
  // As outside a secure context.
  await copies(await open(() => Object.defineProperty(Navigator.prototype, "clipboard", { get: () => undefined })));
});

test("copies reach the clipboard through navigator.clipboard alone", async () => {
  // As in a browser that fires no clipboard event for the keys.
  await copies(
    await open(() => {
      for (const name of ["copy", "cut"]) window.addEventListener(name, event => event.stopImmediatePropagation(), true);
    }),
  );
});
