# The WebGPU build as an equal of the WebGL2 build

Status: done in headless Chromium on SwiftShader. This file fixed the goal and the completion conditions before the work; results are recorded at the end.

## The wall

- **Current limit.** The loader starts the WebGPU build whenever the browser can get a WebGPU device. That is the build most visitors get in Chrome, Edge and Safari. But nothing has checked it. The clipboard plan and PR #32 both list "the WebGPU Web build" under *Not verified*: in headless Chromium it "panics in the renderer". So every Web feature (IME, ARIA mirror, clipboard, files, view state) has been checked only on WebGL2. It is not known whether the preferred build draws correctly or behaves the same.
- **What a first look found** (2026-12-01, headless Chromium 1243, SwiftShader, `apps/web/build.sh` output):
  1. *The harness, not the build, loses the device.* With the flags the e2e tests pass for WebGPU (`--use-angle=swiftshader --enable-unsafe-webgpu --enable-features=Vulkan`), presenting any WebGPU canvas drops the instance. Even a 10-line page with no noa-gpui code does this (`OperationError: Instance dropped`). Later calls then fail; that is the "panic" recorded before. With `--use-angle=vulkan --use-vulkan=swiftshader` both the plain page and the WebGPU build render and keep their device.
  2. *The WebGPU build draws differently.* The desktop reference (the CPU renderer, `--snapshot`) and the WebGL2 build give the same colors. The WebGPU build does not. A 25 % alpha swatch over white is (251, 236, 239) instead of (251, 244, 245), and a 50 % swatch is (230, 143, 158) instead of (232, 176, 182). Text and anti-aliased edges are also heavier. 1.8–4.0 % of the pixels of the first screen of the `ui`, `minios` and `catalog` scenes differ by more than 2 levels.
  3. *Two clipboard e2e tests fail on WebGPU* (11 of 13 Web e2e tests pass): after Ctrl+C the ARIA mirror still shows `''` or `'c'` where the field holds `copy me`.
- **Cause of 2.** A WebGPU canvas offers only `bgra8unorm` / `rgba8unorm` (and `rgba16float`), never an `-srgb` format. `GpuContext` takes the first format when there is no sRGB one. `Renderer` then runs in its non-sRGB mode: it blends in sRGB space and glyphon uses `ColorMode::Web`. Desktop and WebGL2 blend in linear space. WebGPU allows a canvas to be configured with an sRGB *view* format (`viewFormats`), and wgpu passes `SurfaceConfiguration::view_formats` through. The renderer never asks for one.

## Goal

The WebGPU Web build is verified to run, to draw the same pixels as the WebGL2 build (and so the desktop), and to pass every Web e2e test that the WebGL2 build passes. One command checks this on both builds without a GPU.

## Completion conditions

Checked in headless Chromium (SwiftShader) against the real `apps/web/build.sh` output, at 1280×800:

1. **Same pixels.** On the first screen of the `ui`, `minios` and `catalog` scenes, at most 0.1 % of the pixels of the WebGPU build differ from the WebGL2 build by more than 2 levels in any channel. The strip of the header that names the backend is left out. Before the change this was 1.8–4.0 %.
2. **Same colors as the desktop.** The four `.background(color.with_alpha(...))` swatches of the catalog are within 2 levels of the desktop reference on the WebGPU build.
3. **The check fails without the fix.** The same parity test run against the build from before the change fails.
4. **Same behaviour.** Every Web e2e test (clipboard, files, view state, and the new parity test) passes on both builds. Each build passes three runs in a row.
5. **One command.** A script builds both variants (or uses a given dist) and runs the whole Web e2e suite on both backends with flags under which WebGPU keeps its device. It exits non-zero on any failure.

Preserved: desktop rendering (surfaces that offer an sRGB format take the same path as before), every existing test, the WebGL2 floor (no new GPU features), no new dependencies, no change to `scripts/verify.sh` or `.github/` (wiring the Web suite into CI is left to a maintainer, AGENTS.md).

## Open assumptions (to check)

- Chromium's WebGPU canvas accepts `viewFormats: ["rgba8unorm-srgb"]` with `rgba8unorm` (or bgra) and renders through an sRGB view the same as WebGL2's sRGB default framebuffer.
- The two clipboard failures come from the test reading the ARIA mirror before the next frame (WebGPU frames take about 88 ms on SwiftShader, WebGL2 about 17 ms), not from a WebGPU-specific bug. If the mirror never catches up, it is a bug.

## Verification

- Unit tests (desktop, no GPU) for the choice of surface and view format.
- `apps/web/tests/render.e2e.mjs`: the parity checks above, with the build from before the change as a negative control.
- The one-command run of all Web e2e suites on both backends, three times.
- `./scripts/verify.sh --full`.

## Results

Design: [docs/architecture.md, "Web Rendering Parity"](../architecture.md#appendix-web-rendering-parity).

| Condition | Result | Evidence |
| --- | --- | --- |
| 1. Same pixels | met | `render.e2e.mjs`: `ui`, `minios`, `catalog` and the catalog's visual effect views. Outside the backend's name, `minios` and the other screens are pixel-identical (0 pixels over 2 levels; with the name strip included, 0.07 %, all inside it) |
| 2. Same colors as the desktop | met | The swatches on the WebGPU build are (214, 69, 93), (232, 176, 182), (244, 220, 222), (251, 244, 245): equal to the desktop CPU reference and to WebGL2 |
| 3. Fails without the fix | met | Against the build from before: all four cases fail, with 17,135–40,281 of 1,000,960 pixels over 2 levels |
| 4. Same behaviour | met | `run.sh` three times in a row: parity 4/4, clipboard + files + view state 13/13 on WebGPU and 13/13 on WebGL2, each time; then once more from a clean `dist` with the build |
| 5. One command | met | `apps/web/tests/run.sh` (exit 1 and names the failed suite when the parity test fails against the old build) |

- Assumption 1 held: Chromium takes `viewFormats: ["rgba8unorm-srgb"]`, and the renderer's offscreen material pass works in that format too.
- Assumption 2 held: on WebGPU the ARIA mirror showed `''` or `'cop'` right after the copy, and `copy me` 60–170 ms later. The test now waits for it as it waits for every other mirror read. With that alone, the old WebGPU build passes the clipboard tests too: the failures were the test's timing, not the build.
- The parity test checks that the renderer's own log names the backend (`(BrowserWebGpu)` / `(Gl)`). A dist whose `webgpu.js` is really the WebGL2 build fails it.
- `./scripts/verify.sh --full`: every check passes except `gpu`, which has no adapter here. With Chromium's SwiftShader Vulkan driver (`VK_ICD_FILENAMES=/opt/pw-browsers/chromium-1243/chrome-linux64/vk_swiftshader_icd.json ./scripts/verify.sh`), all four checks pass, including the 19 GPU render tests.

Not verified:

- Real GPUs, and browsers other than Chromium (Safari and Firefox support `viewFormats` on a canvas per the WebGPU spec, but were not run).
- Recovering from a lost WebGPU device: the app does not try. That is how the old harness failed, and real browsers lose devices too (GPU process restarts). It is the next candidate.
- `run.sh` is not wired into `scripts/verify.sh` or CI: that needs a maintainer's agreement (AGENTS.md). The CI runner would need Node, Playwright's Chromium, the wasm target and `wasm-bindgen-cli` 0.2.130.
