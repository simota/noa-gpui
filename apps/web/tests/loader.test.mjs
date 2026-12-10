// Run with Node's standard library only:
// node --test apps/web/tests/loader.test.mjs
//
// Runs the module script from index.html as a function, its one dynamic import handed
// synthetic backend modules, with a small DOM fixture. It does not cover a real
// browser, Wasm/GPU, CSS layout or screen readers. NOA_WEB_HTML can point to a baseline
// HTML.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { setImmediate } from "node:timers/promises";
import { test } from "node:test";
import vm from "node:vm";

const html = readFileSync(process.env.NOA_WEB_HTML || new URL("../index.html", import.meta.url), "utf8");
const script = html.match(/<script type="module">([\s\S]*?)<\/script>/)?.[1];
assert.ok(script, "the real loader's module script is present");
assert.equal(script.split("await import(").length, 2, "the loader imports its builds in one place");
const loader = new vm.Script(`"use strict"; (async () => {${script.replace("await import(", "await backendModule(")}\n})()`);

function deferred() {
  let resolve;
  const promise = new Promise(done => { resolve = done; });
  return { promise, resolve };
}

async function harness({ query = "?scene=catalog", origin = "https://demo.example", pathname = "/demo/", gpu = false, backends = {}, rejects = {}, width = 1280, height = 800, dpr = 2 } = {}) {
  const events = { imports: [], starts: [], canvases: [], info: [], warnings: [], fetched: [], reloads: 0, probes: 0, devicesDestroyed: 0 };
  const elements = new Map();
  const document = { documentElement: { dataset: {} }, activeElement: null };

  function element(tag, attrs = "", text = "") {
    const attributes = new Map([...attrs.matchAll(/([\w-]+)="([^"]*)"/g)].map(m => [m[1], m[2]]));
    const listeners = new Map();
    return {
      tagName: tag.toUpperCase(),
      textContent: text,
      hidden: /(?:^|\s)hidden(?:\s|=|$)/.test(attrs),
      children: [],
      clientWidth: width,
      clientHeight: height,
      setAttribute(name, value) { attributes.set(name, String(value)); },
      removeAttribute(name) { attributes.delete(name); },
      getAttribute(name) { return attributes.get(name) ?? null; },
      replaceChildren(...children) { this.children = children; },
      addEventListener(type, callback) { listeners.set(type, callback); },
      click() { listeners.get("click")?.(); },
      focus() { document.activeElement = this; },
    };
  }

  // Read the real markup's IDs, initial text and attributes. Missing/renamed
  // elements therefore fail rather than being manufactured by the fixture.
  for (const m of html.matchAll(/<([a-z][\w-]*)\b([^>]*)>([^<]*)/g)) {
    const id = m[2].match(/\bid="([^"]+)"/)?.[1];
    if (id) elements.set(id, element(m[1], m[2], m[3]));
  }
  document.getElementById = id => elements.get(id) ?? null;
  document.createElement = tag => {
    const node = element(tag);
    if (tag === "canvas") events.canvases.push(node);
    return node;
  };
  const location = { origin, search: query, pathname, reload() { events.reloads++; } };
  const navigator = gpu ? {
    gpu: {
      async requestAdapter() {
        events.probes++;
        if (gpu === "no-adapter") return null;
        if (gpu === "adapter-error") throw new Error("adapter probe failed");
        return { async requestDevice() {
          if (gpu === "device-error") throw new Error("device probe failed");
          return { destroy() { events.devicesDestroyed++; } };
        } };
      },
    },
  } : {};
  const context = vm.createContext({
    document, navigator, location, window: { devicePixelRatio: dpr }, URLSearchParams,
    async fetch(url) {
      events.fetched.push(url);
      return { ok: true, async arrayBuffer() { return new ArrayBuffer(4); } };
    },
    console: {
      info(...args) { events.info.push(args); },
      warn(...args) { events.warnings.push(args); },
    },
  });
  context.backendModule = async specifier => {
    events.imports.push(specifier);
    const behavior = backends[specifier] ?? {};
    if (behavior.importError) throw new Error(behavior.importError);
    const mod = {
      async default() {
        if (behavior.load) await behavior.load;
        if (behavior.loadError) throw new Error(behavior.loadError);
      },
      async start(canvas, passedQuery, font) {
        events.starts.push({ specifier, canvas, query: passedQuery, font });
        if (behavior.startError) throw new Error(behavior.startError);
      },
    };
    if (!behavior.stale) {
      mod.rejected_parameter = (passedQuery) => {
        for (const option of passedQuery.replace(/^\?+/, "").split("&").filter(Boolean)) {
          const trimmed = option.replace(/^-+/, "");
          const eq = trimmed.indexOf("=");
          const parameter = eq === -1 ? trimmed : trimmed.slice(0, eq);
          const value = eq === -1 ? "" : trimmed.slice(eq + 1);
          const rule = rejects[parameter];
          const expected = typeof rule === "function" ? rule(value) : rule;
          if (expected) return { parameter, value, expected };
        }
        return undefined;
      };
    }
    return mod;
  };
  const completed = loader.runInContext(context);
  // Let the module reach an asynchronous backend boundary without a timing delay.
  await setImmediate();
  return { events, elements, document, location, completed };
}

test("without WebGPU, the WebGL2 build starts and receives the exact query and canvas size", async () => {
  const query = "?scene=minios&count=13&unrecognized=value%20with%20spaces";
  const h = await harness({ query, width: 321, height: 481, dpr: 1.5 });
  await h.completed;
  assert.deepEqual(h.events.imports, ["./webgl2.js"]);
  assert.equal(h.events.starts[0].query, query);
  assert.equal(h.events.starts[0].font.length, 4, "the Japanese font it fetched");
  assert.deepEqual(h.events.fetched, ["fonts/NotoSansJP-Regular.otf"]);
  assert.equal(h.events.starts[0].canvas.width, 482);
  assert.equal(h.events.starts[0].canvas.height, 722);
  assert.equal(h.document.documentElement.dataset.backend, "webgl2");
  assert.equal(h.events.warnings.length, 0);
  assert.equal(h.events.info.length, 1);
});

test("a usable WebGPU probe destroys its temporary device and prefers WebGPU", async () => {
  const h = await harness({ gpu: true });
  await h.completed;
  assert.deepEqual(h.events.imports, ["./webgpu.js"]);
  assert.equal(h.events.probes, 1);
  assert.equal(h.events.devicesDestroyed, 1);
  assert.equal(h.document.documentElement.dataset.backend, "webgpu");
});

test("missing adapters and failed adapter/device probes use WebGL2", async () => {
  for (const gpu of ["no-adapter", "adapter-error", "device-error"]) {
    const h = await harness({ gpu });
    await h.completed;
    assert.deepEqual(h.events.imports, ["./webgl2.js"], gpu);
    assert.equal(h.document.documentElement.dataset.backend, "webgl2", gpu);
  }
});

test("a failed WebGPU start retries WebGL2 on a fresh canvas and keeps diagnostics", async () => {
  const h = await harness({ gpu: true, backends: { "./webgpu.js": { startError: "first device failed" } } });
  await h.completed;
  assert.deepEqual(h.events.imports, ["./webgpu.js", "./webgl2.js"]);
  assert.equal(h.events.canvases.length, 2);
  assert.notEqual(h.events.starts[0].canvas, h.events.starts[1].canvas);
  assert.equal(h.elements.get("app").children[0], h.events.starts[1].canvas);
  assert.equal(h.document.documentElement.dataset.backend, "webgl2");
  assert.equal(h.events.warnings.length, 1);
  assert.match(String(h.events.warnings[0][1]), /first device failed/);
});

test("import and Wasm initialization errors also fall back", async () => {
  for (const first of [{ importError: "download failed" }, { loadError: "wasm initialization failed" }]) {
    const h = await harness({ gpu: true, backends: { "./webgpu.js": first } });
    await h.completed;
    assert.deepEqual(h.events.imports, ["./webgpu.js", "./webgl2.js"]);
    assert.equal(h.events.canvases.length, 1, "only a backend that starts needs a canvas");
    assert.equal(h.document.documentElement.dataset.backend, "webgl2");
  }
});

test("a forced backend is the only build tried", async () => {
  for (const backend of ["webgpu", "webgl2"]) {
    const specifier = `./${backend}.js`;
    const h = await harness({ query: `?scene=catalog&backend=${backend}`, gpu: true, backends: { [specifier]: { startError: "forced failure" } } });
    await h.completed;
    assert.deepEqual(h.events.imports, [specifier]);
    assert.equal(h.events.probes, 0);
    assert.equal(h.document.documentElement.dataset.backend, undefined);
    assert.match(h.elements.get("error").textContent, /forced failure/);
    assert.equal(h.events.warnings.length, 1);
  }
});

test("zero-sized hosts still create a nonzero canvas", async () => {
  const h = await harness({ width: 0, height: 0, dpr: 0 });
  await h.completed;
  assert.equal(h.events.canvases[0].width, 1);
  assert.equal(h.events.canvases[0].height, 1);
});

test("loading has a named status and stays visible until the backend starts", async () => {
  const load = deferred();
  const h = await harness({ backends: { "./webgl2.js": { load: load.promise } } });
  try {
    assert.ok(h.elements.get("startup"), "there is a startup surface");
    assert.equal(h.elements.get("startup").hidden, false);
    assert.equal(h.elements.get("app").getAttribute("aria-busy"), "true");
    assert.equal(h.elements.get("startup-status").getAttribute("role"), "status");
    assert.match(h.elements.get("startup-status").textContent, /Loading/);
  } finally {
    load.resolve();
    await h.completed;
  }
  assert.equal(h.elements.get("startup").hidden, true);
  assert.equal(h.elements.get("app").getAttribute("aria-busy"), null);
});

test("fallback remains visibly in progress until the second backend is ready", async () => {
  const load = deferred();
  const h = await harness({ gpu: true, backends: {
    "./webgpu.js": { startError: "unavailable" },
    "./webgl2.js": { load: load.promise },
  } });
  try {
    assert.ok(h.elements.get("startup-status"), "fallback has a status region");
    assert.match(h.elements.get("startup-status").textContent, /Trying a compatible option/);
    assert.equal(h.elements.get("startup").hidden, false);
    assert.equal(h.elements.get("recovery").hidden, true);
  } finally {
    load.resolve();
    await h.completed;
  }
  assert.equal(h.elements.get("startup").hidden, true);
  assert.equal(h.document.documentElement.dataset.backend, "webgl2");
});

test("complete failure exposes recovery, keeps both errors, and focuses the retry button", async () => {
  const h = await harness({ gpu: true, backends: {
    "./webgpu.js": { startError: "first failed" },
    "./webgl2.js": { startError: "second failed" },
  } });
  await h.completed;
  assert.ok(h.elements.get("recovery"), "there is an actionable recovery state");
  assert.equal(h.elements.get("startup").hidden, false);
  assert.equal(h.elements.get("startup-status").hidden, true);
  assert.equal(h.elements.get("recovery").hidden, false);
  assert.equal(h.elements.get("app").getAttribute("aria-busy"), null);
  assert.equal(h.elements.get("error-summary").getAttribute("role"), "alert");
  assert.ok(h.elements.get("error-summary").textContent.trim());
  assert.match(h.elements.get("error").textContent, /webgpu: Error: first failed/);
  assert.match(h.elements.get("error").textContent, /webgl2: Error: second failed/);
  assert.equal(h.events.warnings.length, 2);
  assert.equal(h.document.activeElement, h.elements.get("retry"));
});

test("retry reloads the whole page without replacing its scene or forced backend", async () => {
  const query = "?scene=minios&backend=webgl2&count=100";
  const h = await harness({ query, backends: { "./webgl2.js": { importError: "offline" } } });
  await h.completed;
  const retry = h.elements.get("retry");
  assert.ok(retry, "a native button provides the retry action");
  assert.equal(retry.tagName, "BUTTON");
  assert.equal(retry.getAttribute("type"), "button");
  retry.click();
  assert.equal(h.events.reloads, 1);
  assert.equal(h.location.search, query);
});

const scenes = "scene can be ui, catalog, minios, showcase or stress";

/** The recovery card as a rejected option leaves it. */
function assertAsksForAnotherAddress(h, summary, href) {
  assert.equal(h.elements.get("startup").hidden, false);
  assert.equal(h.elements.get("startup-status").hidden, true);
  assert.equal(h.elements.get("recovery").hidden, false);
  assert.equal(h.elements.get("app").getAttribute("aria-busy"), null);
  assert.match(h.elements.get("startup-title").textContent, /address/);
  assert.equal(h.elements.get("error-summary").getAttribute("role"), "alert");
  assert.equal(h.elements.get("error-summary").textContent, summary);
  for (const graphics of ["graphics-help", "retry", "details"]) {
    assert.equal(h.elements.get(graphics).hidden, true, `${graphics} is for graphics failures`);
  }
  const open = h.elements.get("open-understood");
  assert.equal(open.tagName, "A");
  assert.equal(open.hidden, false);
  assert.equal(open.getAttribute("href"), href);
  assert.equal(h.document.activeElement, open);
  assert.equal(h.events.starts.length, 0, "the demo is not started with an address it refuses");
  assert.equal(h.events.canvases.length, 0);
  assert.equal(h.document.documentElement.dataset.backend, undefined);
  assert.equal(h.events.warnings.length, 0, "no graphics failure is logged");
  return open;
}

test("a scene the demo does not have is named with the scenes it has, and no other build is tried", async () => {
  const h = await harness({ query: "?scene=nope&count=7&backend=webgpu", gpu: true, rejects: { scene: scenes } });
  await h.completed;
  assert.deepEqual(h.events.imports, ["./webgpu.js"]);
  const open = assertAsksForAnotherAddress(h, `“scene=nope” isn’t understood: ${scenes}.`, "https://demo.example/demo/?count=7&backend=webgpu");
  assert.equal(open.textContent, "Open the demo without scene=nope");

  const fallback = await harness({ query: "?scene=nope", gpu: true, rejects: { scene: scenes } });
  await fallback.completed;
  assert.deepEqual(fallback.events.imports, ["./webgpu.js"], "WebGL2 would refuse it too");
  assertAsksForAnotherAddress(fallback, `“scene=nope” isn’t understood: ${scenes}.`, "https://demo.example/demo/");
});

test("a backend that is neither build is a rejected option, not a graphics failure", async () => {
  const h = await harness({ query: "?scene=minios&backend=nope&view-state=off", gpu: true });
  await h.completed;
  assert.ok(!h.events.imports.includes("./nope.js"), "no build of that name is asked for");
  const open = assertAsksForAnotherAddress(
    h,
    "“backend=nope” isn’t understood: backend can be webgpu or webgl2.",
    "https://demo.example/demo/?scene=minios&view-state=off",
  );
  assert.equal(open.textContent, "Open the demo without backend=nope");
});

test("every rejected option is named at once and the way out keeps the others as they were written", async () => {
  const options = "the options are scene, count, bench, backend and view-state";
  const h = await harness({
    query: "?--scene=nope&foo=1&count=7&backend=nope&foo=2&view-state=my%20desk",
    rejects: { scene: scenes, foo: options },
  });
  await h.completed;
  const open = assertAsksForAnotherAddress(
    h,
    "“backend=nope” isn’t understood: backend can be webgpu or webgl2.\n"
      + `“scene=nope” isn’t understood: ${scenes}.\n`
      + `“foo=1” isn’t understood: ${options}.\n`
      + `“foo=2” isn’t understood: ${options}.`,
    "https://demo.example/demo/?count=7&view-state=my%20desk",
  );
  assert.equal(open.textContent, "Open the demo without backend=nope and scene=nope and foo=1 and foo=2");
});

test("the way out is built from location.origin and can never leave the site", async () => {
  const h = await harness({
    origin: "https://demo.example",
    pathname: "//evil.example/",
    query: "?backend=nope",
  });
  await h.completed;
  const open = assertAsksForAnotherAddress(
    h,
    "“backend=nope” isn’t understood: backend can be webgpu or webgl2.",
    "https://demo.example//evil.example/",
  );
  assert.equal(new URL(open.getAttribute("href"), "https://demo.example").origin, "https://demo.example");

  const opaque = await harness({
    origin: "null",
    pathname: "//evil.example/",
    query: "?backend=nope",
  });
  await opaque.completed;
  const opaqueOpen = assertAsksForAnotherAddress(
    opaque,
    "“backend=nope” isn’t understood: backend can be webgpu or webgl2.",
    "/evil.example/",
  );
  assert.ok(!opaqueOpen.getAttribute("href").startsWith("//"), "opaque origin never produces a protocol-relative href");
});

test("extra leading question marks and repeated options keep valid values so the link matches its text", async () => {
  const validScene = v => (["ui", "catalog", "minios", "showcase", "stress"].includes(v) ? undefined : scenes);

  const doubleQ = await harness({ query: "??scene=nope", rejects: { scene: validScene } });
  await doubleQ.completed;
  const doubleQOpen = assertAsksForAnotherAddress(
    doubleQ,
    `“scene=nope” isn’t understood: ${scenes}.`,
    "https://demo.example/demo/",
  );
  assert.equal(doubleQOpen.textContent, "Open the demo without scene=nope");

  const repeatedScene = await harness({
    query: "?scene=catalog&scene=nope",
    rejects: { scene: validScene },
  });
  await repeatedScene.completed;
  const repeatedSceneOpen = assertAsksForAnotherAddress(
    repeatedScene,
    `“scene=nope” isn’t understood: ${scenes}.`,
    "https://demo.example/demo/?scene=catalog",
  );
  assert.equal(repeatedSceneOpen.textContent, "Open the demo without scene=nope");

  const repeatedBackend = await harness({
    query: "?backend=webgl2&backend=nope&scene=minios",
  });
  await repeatedBackend.completed;
  const repeatedBackendOpen = assertAsksForAnotherAddress(
    repeatedBackend,
    "“backend=nope” isn’t understood: backend can be webgpu or webgl2.",
    "https://demo.example/demo/?backend=webgl2&scene=minios",
  );
  assert.equal(repeatedBackendOpen.textContent, "Open the demo without backend=nope");

  const bareViewState = await harness({
    query: "?view-state&scene=catalog",
    rejects: {
      "view-state": v => (v ? undefined : "view-state is off or a name, such as desk"),
    },
  });
  await bareViewState.completed;
  const bareOpen = assertAsksForAnotherAddress(
    bareViewState,
    "“view-state” isn’t understood: view-state is off or a name, such as desk.",
    "https://demo.example/demo/?scene=catalog",
  );
  assert.equal(bareOpen.textContent, "Open the demo without view-state");
});

test("a stale cached build without rejected_parameter starts instead of reporting a graphics failure", async () => {
  const h = await harness({
    query: "?scene=catalog",
    backends: { "./webgl2.js": { stale: true } },
  });
  await h.completed;
  assert.equal(h.events.starts.length, 1);
  assert.equal(h.document.documentElement.dataset.backend, "webgl2");
  assert.equal(h.elements.get("startup").hidden, true);
  assert.equal(h.events.warnings.length, 0);

  const badBackend = await harness({
    query: "?backend=nope&scene=catalog",
    backends: { "./webgl2.js": { stale: true } },
  });
  await badBackend.completed;
  assertAsksForAnotherAddress(
    badBackend,
    "“backend=nope” isn’t understood: backend can be webgpu or webgl2.",
    "https://demo.example/demo/?scene=catalog",
  );
});

test("a graphics failure keeps its own text and Try again, without the way out of a rejected option", async () => {
  const h = await harness({ query: "?scene=catalog&backend=webgl2", backends: { "./webgl2.js": { startError: "no context" } } });
  await h.completed;
  assert.equal(h.elements.get("startup-title").textContent, "The demo couldn’t start");
  assert.equal(h.elements.get("error-summary").textContent, "Loading the graphics backend failed.");
  assert.match(h.elements.get("graphics-help").textContent, /graphics support/);
  for (const shown of ["graphics-help", "retry", "details"]) {
    assert.equal(h.elements.get(shown).hidden, false, shown);
  }
  assert.equal(h.elements.get("open-understood").hidden, true);
  assert.equal(h.document.activeElement, h.elements.get("retry"));
});

test("the way out and Try again share the focus and forced-colors rules", () => {
  for (const id of ["open-understood", "retry"]) {
    assert.match(html, new RegExp(`id="${id}" class="action"`), id);
  }
  assert.match(html, /\.action:focus-visible[^{]*\{ outline: 3px solid var\(--focus\)/);
  const forced = html.match(/@media \(forced-colors: active\) \{([\s\S]*?)\n    \}/)?.[1] ?? "";
  assert.match(forced, /#retry \{ border-color: ButtonText; \}/);
  assert.match(forced, /#open-understood \{ border-color: LinkText; \}/);
  assert.match(forced, /\.action:focus-visible[^{]*\{ outline-color: Highlight; \}/);
});
