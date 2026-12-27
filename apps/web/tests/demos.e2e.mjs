//   ./apps/web/build.sh            # or a directory with the same files: NOA_WEB_DIST=...
//   node --test apps/web/tests/demos.e2e.mjs
//
// Needs Playwright with its Chromium, as apps/web/tests/clipboard.e2e.mjs does.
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
const viewport = { width: 1280, height: 800 };
const headerButtonIn1280PointWindow = { catalogFromBenchmark: [248, 22], miniOsFromCatalog: [330, 22] };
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
    // SwiftShader's Vulkan for WebGPU and for the page (docs/plans/webgpu-parity.md).
    ? ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan", "--use-vulkan=swiftshader"]
    : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
});

after(async () => {
  await browser?.close();
  server?.close();
  assert.deepEqual(errors, [], "the page threw");
});

async function pageInNewProfile() {
  const context = await browser.newContext({ viewport });
  const page = await context.newPage();
  page.on("pageerror", error => errors.push(error.stack));
  return page;
}

async function started(page) {
  await page.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
}

async function open(page, query) {
  await page.goto(`${origin}/${query}`);
  await started(page);
}

async function arrivesAt(page, search) {
  await page.waitForURL(url => url.search === search, { timeout: 30_000 });
  await started(page);
}

async function mirroredElement(page, role, name) {
  const id = await page.waitForFunction(
    ([role, name]) =>
      [...document.querySelectorAll(`[id^="noa-a11y-"][role="${role}"]`)].find(e => e.getAttribute("aria-label") === name)?.id,
    [role, name],
    { timeout: 30_000 },
  );
  return `#${await id.jsonValue()}`;
}

async function attribute(page, role, name, attribute) {
  const selector = await mirroredElement(page, role, name);
  return page.evaluate(([selector, attribute]) => document.querySelector(selector).getAttribute(attribute), [selector, attribute]);
}

async function clickAsAssistiveTechnology(page, role, name) {
  const selector = await mirroredElement(page, role, name);
  await page.evaluate(selector => document.querySelector(selector).click(), selector);
}

async function focusThroughMirrorAndPress(page, role, name, key) {
  const selector = await mirroredElement(page, role, name);
  await page.evaluate(selector => document.querySelector(selector).focus(), selector);
  await page.waitForFunction(
    selector => document.activeElement.getAttribute("aria-activedescendant") === document.querySelector(selector).id,
    selector,
    { timeout: 10_000 },
  );
  await page.keyboard.press(key);
}

async function choose(page, { role, name, state }) {
  await clickAsAssistiveTechnology(page, role, name);
  await eventually(() => attribute(page, role, name, state), "true", `${name} is chosen`);
}

async function showsAsChosen(page, controls, when) {
  for (const { role, name, state } of controls) {
    await eventually(() => attribute(page, role, name, state), "true", `${name} ${when}`);
  }
}

async function valueOfResultRow(page, name) {
  const value = await page.waitForFunction(
    name => [...document.querySelectorAll('[id^="noa-a11y-"]')].find(e => e.textContent === name)?.nextElementSibling?.textContent,
    name,
    { timeout: 300_000 },
  );
  return value.jsonValue();
}

const showsText = (page, text) =>
  page.evaluate(text => [...document.querySelectorAll('[id^="noa-a11y-"]')].some(e => e.textContent === text), text);

async function eventually(read, expected, message) {
  let value;
  for (let i = 0; i < 50; i++) {
    value = await read();
    if (JSON.stringify(value) === JSON.stringify(expected)) return;
    await new Promise(done => setTimeout(done, 100));
  }
  assert.deepEqual(value, expected, message);
}

async function showsDemoWithItsHeaderMark(page, demo) {
  const own = { Benchmark: ["button", "Increment"], "UI Catalog": ["button", "Search sections and commands"], "Mini OS": ["menuitem", "Demos"] };
  await mirroredElement(page, ...own[demo]);
  if (demo !== "Mini OS") {
    assert.equal(await attribute(page, "button", `${demo} demo`, "aria-pressed"), "true", `${demo} is marked as shown`);
  }
}

const saved = (page, scene) => page.evaluate(key => localStorage.getItem(key), `noa-gpui-demo.${scene}`);

test("the header's buttons open the other demos, the address follows, and Back, Forward and a reload land in the demo it names", async () => {
  const page = await pageInNewProfile();
  const base = `?backend=${backend}&count=500`;
  await open(page, base);
  await showsDemoWithItsHeaderMark(page, "Benchmark");

  await page.mouse.click(...headerButtonIn1280PointWindow.catalogFromBenchmark);
  await arrivesAt(page, `${base}&scene=catalog`);
  await showsDemoWithItsHeaderMark(page, "UI Catalog");

  await page.mouse.click(...headerButtonIn1280PointWindow.miniOsFromCatalog);
  await arrivesAt(page, `${base}&scene=minios`);
  await showsDemoWithItsHeaderMark(page, "Mini OS");

  await page.goBack();
  await arrivesAt(page, `${base}&scene=catalog`);
  await showsDemoWithItsHeaderMark(page, "UI Catalog");
  await page.goBack();
  await arrivesAt(page, base);
  await showsDemoWithItsHeaderMark(page, "Benchmark");
  await page.goForward();
  await arrivesAt(page, `${base}&scene=catalog`);
  await showsDemoWithItsHeaderMark(page, "UI Catalog");

  await page.reload();
  await arrivesAt(page, `${base}&scene=catalog`);
  await showsDemoWithItsHeaderMark(page, "UI Catalog");
  await page.context().close();
});

test("the keyboard opens another demo from the header and the mini OS's Demos menu leads back", async () => {
  const page = await pageInNewProfile();
  await open(page, `?scene=catalog&backend=${backend}`);
  await focusThroughMirrorAndPress(page, "button", "Mini OS demo", "Enter");
  await arrivesAt(page, `?scene=minios&backend=${backend}`);
  await showsDemoWithItsHeaderMark(page, "Mini OS");

  await clickAsAssistiveTechnology(page, "menuitem", "Demos");
  assert.equal(await attribute(page, "menuitemcheckbox", "Mini OS", "aria-checked"), "true", "the menu marks the demo shown");
  await clickAsAssistiveTechnology(page, "menuitem", "Benchmark");
  await arrivesAt(page, `?scene=ui&backend=${backend}`);
  await showsDemoWithItsHeaderMark(page, "Benchmark");
  await page.context().close();
});

test("each demo's view state is kept under its own key across a switch and comes back with it", async () => {
  const page = await pageInNewProfile();
  await open(page, `?scene=catalog&backend=${backend}`);
  await clickAsAssistiveTechnology(page, "tab", "Appearance");
  await eventually(() => attribute(page, "tab", "Appearance", "aria-selected"), "true");
  assert.equal(await saved(page, "catalog"), null, "nothing is written while the page shows");

  await clickAsAssistiveTechnology(page, "button", "Mini OS demo");
  await arrivesAt(page, `?scene=minios&backend=${backend}`);
  await showsDemoWithItsHeaderMark(page, "Mini OS");
  assert.match(await saved(page, "catalog"), /^catalog\.tabs = selected:1$/m, "the catalog's state was written as it was left");
  assert.equal(await saved(page, "minios"), null, "the mini OS has not been left yet");

  await clickAsAssistiveTechnology(page, "menuitem", "Demos");
  await clickAsAssistiveTechnology(page, "menuitem", "UI Catalog");
  await arrivesAt(page, `?scene=catalog&backend=${backend}`);
  await eventually(() => attribute(page, "tab", "Appearance", "aria-selected"), "true", "the catalog's tab after coming back");
  const [catalog, miniOs] = [await saved(page, "catalog"), await saved(page, "minios")];
  assert.match(miniOs, /^minios\./m, "the mini OS's windows are under its key");
  assert.doesNotMatch(miniOs, /^catalog\./m, "and nothing of the catalog's");
  assert.doesNotMatch(catalog, /^minios\./m, "nor the mini OS's under the catalog's");
  await page.context().close();
});

test("a look chosen in one demo holds in the others, after Back and after a reload", async () => {
  const inCatalog = {
    metro: { role: "button", name: "Metro", state: "aria-selected" },
    green: { role: "button", name: "Green", state: "aria-selected" },
    lessMotion: { role: "checkbox", name: "Reduce motion", state: "aria-checked" },
    moreContrast: { role: "checkbox", name: "Increase contrast", state: "aria-checked" },
  };
  const inSettings = {
    metro: { role: "radio", name: "Metro", state: "aria-checked" },
    green: { role: "button", name: "Accent color: Green", state: "aria-selected" },
    lessMotion: { role: "checkbox", name: "Reduce motion", state: "aria-checked" },
    moreContrast: { role: "checkbox", name: "Increase contrast", state: "aria-checked" },
  };
  const page = await pageInNewProfile();
  await open(page, `?scene=catalog&backend=${backend}`);
  await choose(page, inCatalog.metro);
  await choose(page, inCatalog.green);
  await choose(page, inCatalog.lessMotion);

  await clickAsAssistiveTechnology(page, "button", "Mini OS demo");
  await arrivesAt(page, `?scene=minios&backend=${backend}`);
  await clickAsAssistiveTechnology(page, "button", "Settings");
  await showsAsChosen(page, [inSettings.metro, inSettings.green, inSettings.lessMotion], "in the mini OS's Settings");
  assert.equal(await attribute(page, "checkbox", "Increase contrast", "aria-checked"), "false", "contrast was not chosen");
  await choose(page, inSettings.moreContrast);

  await page.goBack();
  await arrivesAt(page, `?scene=catalog&backend=${backend}`);
  await showsAsChosen(page, Object.values(inCatalog), "in the catalog after Back");

  await page.reload();
  await arrivesAt(page, `?scene=catalog&backend=${backend}`);
  await showsAsChosen(page, Object.values(inCatalog), "in the catalog after a reload");
  await page.context().close();
});

test("a benchmark run from its button shows its result and the page goes on", async () => {
  const page = await pageInNewProfile();
  await open(page, `?backend=${backend}&count=500`);
  await mirroredElement(page, "button", "Run benchmark");
  assert.equal(await showsText(page, "Frames per second"), false, "no result before a run");

  await clickAsAssistiveTechnology(page, "button", "Run benchmark");
  await mirroredElement(page, "button", "Stop");
  assert.ok(Number(await valueOfResultRow(page, "Frames per second")) > 0, "frames per second were measured");
  assert.equal(await valueOfResultRow(page, "Frames"), "300", "the run went to its end");
  await mirroredElement(page, "button", "Run benchmark");

  await clickAsAssistiveTechnology(page, "button", "Increment");
  await eventually(() => showsText(page, "Clicked 1 time"), true, "the page answers after the run");
  await page.context().close();
});

const refused = [
  {
    option: "scene=nope",
    query: `?scene=nope&count=7&backend=${backend}`,
    expected: "scene can be ui, catalog, minios, showcase or stress",
    understood: `?count=7&backend=${backend}`,
    demo: "Benchmark",
  },
  {
    option: "backend=nope",
    query: "?backend=nope&scene=minios",
    expected: "backend can be webgpu or webgl2",
    understood: "?scene=minios",
    demo: "Mini OS",
  },
  {
    option: "foo=1",
    query: `?foo=1&scene=catalog&backend=${backend}`,
    expected: "the options are scene, count, bench, backend and view-state",
    understood: `?scene=catalog&backend=${backend}`,
    demo: "UI Catalog",
  },
];

for (const { option, query, expected, understood, demo } of refused) {
  test(`${option} is named with what it can be, and the focused way out starts the demo with the other options`, async () => {
    const page = await pageInNewProfile();
    await page.goto(`${origin}/${query}`);
    await page.waitForFunction(() => !document.getElementById("recovery").hidden, null, { timeout: 120_000 });
    const card = await page.evaluate(() => ({
      title: document.getElementById("startup-title").textContent,
      summary: document.getElementById("error-summary").textContent,
      role: document.getElementById("error-summary").getAttribute("role"),
      focused: document.activeElement.id,
      wayOut: document.getElementById("open-understood").textContent,
      tryAgainHidden: document.getElementById("retry").hidden,
      started: document.documentElement.dataset.backend ?? null,
      canvases: document.querySelectorAll("canvas").length,
    }));
    assert.deepEqual(card, {
      title: "The demo doesn’t understand this address",
      summary: `“${option}” isn’t understood: ${expected}.`,
      role: "alert",
      focused: "open-understood",
      wayOut: `Open the demo without ${option}`,
      tryAgainHidden: true,
      started: null,
      canvases: 0,
    });

    await page.keyboard.press("Enter");
    await arrivesAt(page, understood);
    await showsDemoWithItsHeaderMark(page, demo);
    await page.context().close();
  });
}

test("repeated scene options, extra question marks and bare view-state open the demo their way-out link promises", async () => {
  for (const { query, summary, wayOut, understood, demo } of [
    {
      query: `?scene=catalog&scene=nope&backend=${backend}`,
      summary: "“scene=nope” isn’t understood: scene can be ui, catalog, minios, showcase or stress.",
      wayOut: "Open the demo without scene=nope",
      understood: `?scene=catalog&backend=${backend}`,
      demo: "UI Catalog",
    },
    {
      query: `??scene=nope&backend=${backend}`,
      summary: "“scene=nope” isn’t understood: scene can be ui, catalog, minios, showcase or stress.",
      wayOut: "Open the demo without scene=nope",
      understood: `?backend=${backend}`,
      demo: "Benchmark",
    },
    {
      query: `?view-state&scene=minios&backend=${backend}`,
      summary: "“view-state” isn’t understood: view-state is off or a name, such as desk.",
      wayOut: "Open the demo without view-state",
      understood: `?scene=minios&backend=${backend}`,
      demo: "Mini OS",
    },
  ]) {
    const page = await pageInNewProfile();
    await page.goto(`${origin}/${query}`);
    await page.waitForFunction(() => !document.getElementById("recovery").hidden, null, { timeout: 120_000 });
    const card = await page.evaluate(() => ({
      summary: document.getElementById("error-summary").textContent,
      wayOut: document.getElementById("open-understood").textContent,
      href: document.getElementById("open-understood").getAttribute("href"),
    }));
    assert.equal(card.summary, summary, query);
    assert.equal(card.wayOut, wayOut, query);
    assert.equal(new URL(card.href).origin, origin, query);

    await page.keyboard.press("Enter");
    await arrivesAt(page, understood);
    await showsDemoWithItsHeaderMark(page, demo);
    await page.context().close();
  }
});

test("the text area and a web view follow the canvas when the page scrolls it", async () => {
  const page = await pageInNewProfile();
  await open(page, `?scene=catalog&backend=${backend}&view-state=off`);
  await page.evaluate(() => {
    const scroller = document.createElement("div");
    scroller.id = "scroller";
    scroller.style.cssText = "position: fixed; inset: 0; overflow: auto";
    const app = document.getElementById("app");
    app.style.cssText = "position: relative; height: 100vh; margin-bottom: 200vh";
    app.replaceWith(scroller);
    scroller.append(app);
  });
  const offsets = selector =>
    page.evaluate(selector => {
      const element = document.querySelector(selector)?.getBoundingClientRect();
      const canvas = document.querySelector("canvas").getBoundingClientRect();
      return element && [canvas.top, element.left - canvas.left, element.top - canvas.top];
    }, selector);
  const follows = async selector => {
    const [, left, top] = await offsets(selector);
    for (const y of [120, 0]) {
      await page.evaluate(y => document.getElementById("scroller").scrollTo(0, y), y);
      await eventually(() => offsets(selector), [0 - y, left, top], `${selector} scrolled to ${y}`);
    }
  };

  const field = await mirroredElement(page, "textbox", "Sample text");
  await page.evaluate(field => document.querySelector(field).focus(), field);
  await page.waitForFunction(() => document.activeElement.tagName === "TEXTAREA");
  await page.waitForTimeout(1000);
  await follows("textarea");

  await clickAsAssistiveTechnology(page, "link", "Web view");
  await page.waitForFunction(() => document.querySelector("iframe")?.getBoundingClientRect().height > 0);
  await page.waitForTimeout(1000);
  await follows("iframe");
  await page.context().close();
});
