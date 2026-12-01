// The WebGPU build draws the same pixels as the WebGL2 build (docs/plans/webgpu-parity.md).
//
//   ./apps/web/build.sh            # or a directory with the same files: NOA_WEB_DIST=...
//   node --test apps/web/tests/render.e2e.mjs
//
// Needs Playwright with its Chromium, as clipboard.e2e.mjs does, and both builds. Each
// scene's first screen is rendered by each build in headless Chromium on SwiftShader
// (no GPU needed), and the two screenshots are compared pixel by pixel in the page.
// The WebGL2 build draws into an sRGB framebuffer and matches the desktop renderer;
// a WebGPU canvas has no sRGB format, so this fails if the WebGPU build blends in
// another color space (translucent fills, anti-aliased edges and text come out
// different). Any error the page throws fails the run.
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
for (const backend of ["webgpu", "webgl2"]) {
  assert.ok(existsSync(join(dist, `${backend}.js`)), `no ${backend} build in ${dist}: run ./apps/web/build.sh`);
}

const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".otf": "font/otf" };
const viewport = { width: 1280, height: 800 };
// The header names the backend at its right end ("BrowserWebGpu · 2437 widgets" or
// "Gl · 2437 widgets"): that strip is the only place the two builds should differ.
const backendLabel = { x: 960, y: 0, width: 320, height: 72 };
// A channel may differ this much (rounding), and this share of pixels may differ more.
const levels = 2;
const share = 0.001;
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
  // WebGPU needs a secure context; localhost is one.
  origin = `http://localhost:${server.address().port}`;
  // SwiftShader's Vulkan for both builds: under ANGLE's own SwiftShader presenting a
  // WebGPU canvas drops the GPU instance. WebGL2 runs on ANGLE's Vulkan here.
  browser = await chromium.launch({
    args: ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan", "--use-vulkan=swiftshader"],
  });
});

after(async () => {
  await browser?.close();
  server?.close();
  assert.deepEqual(errors, [], "the page threw");
});

/** A screenshot of a scene's first screen, drawn by one build. `show` runs first. */
async function screenshot(scene, backend, show) {
  const page = await browser.newPage({ viewport });
  page.on("pageerror", error => errors.push(error.stack));
  // The renderer logs the backend it got ("GPU: … (BrowserWebGpu), …" or "(Gl)"): that,
  // not the loader's choice of file, says which build drew.
  const gpu = [];
  page.on("console", message => {
    if (message.text().startsWith("GPU:")) gpu.push(message.text());
  });
  await page.goto(`${origin}/?scene=${scene}&backend=${backend}&view-state=off`);
  await page.waitForFunction(() => document.documentElement.dataset.backend, null, { timeout: 120_000 });
  assert.equal(await page.evaluate(() => document.documentElement.dataset.backend), backend, "the build asked for runs");
  assert.match(gpu.join("\n"), backend === "webgpu" ? /\(BrowserWebGpu\)/ : /\(Gl\)/, `the ${backend} build drew`);
  // Let the first frames settle (images upload, fonts finish loading).
  await page.waitForTimeout(3000);
  if (show) {
    await show(page);
    await page.waitForTimeout(3000);
  }
  const png = await page.screenshot();
  await page.close();
  return png;
}

/** Compares two PNG screenshots in a page; left out: `mask`. */
async function compare(a, b, mask) {
  const page = await browser.newPage();
  try {
    return await page.evaluate(
      async ([a, b, mask, levels]) => {
        const pixels = async base64 => {
          const bitmap = await createImageBitmap(await (await fetch(`data:image/png;base64,${base64}`)).blob());
          const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
          const context = canvas.getContext("2d");
          context.drawImage(bitmap, 0, 0);
          return context.getImageData(0, 0, bitmap.width, bitmap.height);
        };
        const [x, y] = await Promise.all([pixels(a), pixels(b)]);
        if (x.width !== y.width || x.height !== y.height) return { error: "the sizes differ" };
        let counted = 0;
        let over = 0;
        let worst = 0;
        let first;
        for (let row = 0; row < x.height; row++) {
          for (let column = 0; column < x.width; column++) {
            if (column >= mask.x && column < mask.x + mask.width && row >= mask.y && row < mask.y + mask.height) continue;
            counted++;
            const i = (row * x.width + column) * 4;
            const d = Math.max(
              Math.abs(x.data[i] - y.data[i]),
              Math.abs(x.data[i + 1] - y.data[i + 1]),
              Math.abs(x.data[i + 2] - y.data[i + 2]),
            );
            worst = Math.max(worst, d);
            if (d > levels) {
              over++;
              first ??= { column, row, a: [...x.data.slice(i, i + 3)], b: [...y.data.slice(i, i + 3)] };
            }
          }
        }
        return { counted, over, worst, first };
      },
      [a.toString("base64"), b.toString("base64"), mask, levels],
    );
  } finally {
    await page.close();
  }
}

const cases = [
  { name: "the ui scene", scene: "ui" },
  { name: "the minios scene", scene: "minios" },
  { name: "the catalog scene", scene: "catalog" },
  {
    // Materials are drawn offscreen in the frame's format and blurred.
    name: "the catalog's visual effect view",
    scene: "catalog",
    // "Visual effect view" in the catalog's section list, at 1280×800.
    show: page => page.mouse.click(83, 424),
  },
];

for (const { name, scene, show } of cases) {
  test(`${name} draws the same on WebGPU as on WebGL2`, async () => {
    const webgl2 = await screenshot(scene, "webgl2", show);
    const webgpu = await screenshot(scene, "webgpu", show);
    const result = await compare(webgl2, webgpu, backendLabel);
    assert.equal(result.error, undefined);
    assert.ok(
      result.over <= result.counted * share,
      `${result.over} of ${result.counted} pixels differ by more than ${levels} levels ` +
        `(at most ${Math.floor(result.counted * share)} may; the largest difference is ${result.worst}); ` +
        `first at ${JSON.stringify(result.first)} (WebGL2, WebGPU)`,
    );
  });
}
