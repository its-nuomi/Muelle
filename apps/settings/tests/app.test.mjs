import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { runInThisContext } from "node:vm";
import test from "node:test";
import * as React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithEsbuild } from "vite";

// Exercise the actual App and controls without WebView, registry, network or timers.
// Compilation alone cannot catch a conditional accidentally rendered as JSX text.
const source = fileURLToPath(new URL("../src/", import.meta.url));
const wallpaperCount = JSON.parse(readFileSync(new URL("../wallpapers/catalog.json", import.meta.url), "utf8")).length;
const require = createRequire(import.meta.url);
const compiled = new Map();
for (const file of readdirSync(source).filter((name) => /\.tsx?$/.test(name))) {
  const filename = path.join(source, file);
  const { code } = await transformWithEsbuild(readFileSync(filename, "utf8"), filename, {
    format: "cjs", jsx: "automatic",
  });
  compiled.set(filename, runInThisContext(`(function(require,module,exports){${code}\n})`, { filename }));
}
const texts = Object.fromEntries(["en", "es", "fr", "de", "zh", "zh-TW", "hi", "ar", "bn", "pt", "ru", "ko", "fa", "tr"].map((language) => [
  language, JSON.parse(readFileSync(path.join(source, "i18n", `${language}.json`), "utf8")),
]));
const base = {
  language: "en", menuBar: true, smartHide: false,
  iconSize: 48, magnifiedSize: 77,
  magnification: true, dockPosition: "bottom", genie: true, genieSpeed: "normal",
  dockDensity: "normal", dockAutoHideSpeed: "fast", showStart: true,
  showTrash: true, pinExplorer: true,
  showDownloads: true,
  showOtherWorkspaces: false,
  menuBarIslandStyle: "notch", menuBarIslandDarkPopups: true, dockShimmer: true, checkUpdates: false, appearance: "auto",
  pinned: [], recent: [], shortcutsFolder: null,
  search: {
    enabled: true, hotkey: "Win+S", monitor: "mouse", keepQuery: true, closeOnBlur: true,
    width: 680, position: 17, maxRows: 10, compact: false, headers: false, style: "spotlight", launchBlur: true, launchDim: 30, theme: "dock", glass: true, opacity: 80, corners: 20,
    showApps: true, showSystemSettings: true, showFolders: true, showFiles: true, showContents: true,
    showDefinitions: true, showCalculator: true, showAddresses: true, showWebSearch: true,
    contentResults: 3, learn: true,
    standardFolders: { desktop: true, documents: true, downloads: true, pictures: true, music: true, videos: true },
    folders: [], excludedFolders: [], hiddenFiles: false, refreshMinutes: 2,
    engine: "google", customSearch: "", keywordsEnabled: true,
    keywords: [{ word: "yt", url: "https://www.youtube.com/results?search_query={query}" }],
  },
};
const settle = async () => { for (let i = 0; i < 12; i++) await Promise.resolve(); };
function* elements(node) {
  if (Array.isArray(node)) { for (const child of node) yield* elements(child); }
  else if (React.isValidElement(node)) { yield node; yield* elements(node.props.children); }
}

function fixture(section = "menubar", config = {}, save = async () => { }, galleryNative = {}) {
  const states = [], refs = [], effects = [], timers = new Map(), calls = [], listeners = new Map(), nativeEvents = new Map();
  let settingsTarget = galleryNative.settingsTarget ?? null;
  let stateIndex = 0, refIndex = 0, nextTimer = 0, now = 0, close;
  const loaded = { ...base, ...config };
  const gallery = section === "gallery";
  const weather = section === "weather";
  const weatherCalls = [];
  const wallpaperCalls = [], wallpaperPreviews = [], slideshowCalls = [], clockPicks = [], mascotPreviews = [], iconPicks = [];
  const browser = {
    addEventListener(event, callback) { assert.ok(!listeners.has(event)); listeners.set(event, callback); },
    removeEventListener(event) { listeners.delete(event); },
    setTimeout(callback, delay) { const id = ++nextTimer; timers.set(id, { callback, delay, due: now + delay }); return id; },
    clearTimeout(id) { timers.delete(id); },
  };
  globalThis.window = browser;
  const hooks = {
    ...React,
    useState(initial) {
      const index = stateIndex++;
      if (!(index in states)) states[index] = !gallery && !weather && index === 0 ? { ...loaded } : !gallery && !weather && initial === "dock" ? section : initial;
      return [states[index], (value) => { states[index] = typeof value === "function" ? value(states[index]) : value; }];
    },
    useRef(initial) { const index = refIndex++; return refs[index] ??= { current: initial }; },
    useCallback(callback) { return callback; },
    useEffect(callback) { effects.push(callback); },
  };
  const nativeWindow = {
    themes: [],
    onCloseRequested(callback) { close = callback; return Promise.resolve(() => { }); },
    setTheme(theme) { this.themes.push(theme); return Promise.resolve(); },
  };
  const mocks = {
    "@tauri-apps/api/app": { getVersion: async () => "0.1.26" },
    "@tauri-apps/api/event": {
      listen: async (event, callback) => {
        nativeEvents.set(event, callback);
        return () => nativeEvents.delete(event);
      }
    },
    "@tauri-apps/api/window": { getCurrentWindow: () => nativeWindow },
    "@tauri-apps/api/core": {
      Channel: class { onmessage = () => { }; }, invoke: async (command, args) => {
        switch (command) {
          case "search_weather_cities": weatherCalls.push({ search: args.query, language: args.language }); return galleryNative.searchCities?.(args.query);
          case "locate_weather": weatherCalls.push("locate"); return galleryNative.locateWeather?.();
          case "cancel_weather_location": weatherCalls.push("cancel"); return;
          case "open_weather_location_settings": weatherCalls.push("privacy"); return;
          case "open_weather_attribution": weatherCalls.push("source"); return;
          case "get_config": return { ...loaded };
          case "settings_target": { const target = settingsTarget; settingsTarget = null; return target; }
          case "get_autostart": return false;
          case "windows_preferences": return {
            animations: true,
            displays: typeof galleryNative.displays === "function" ? galleryNative.displays() : galleryNative.displays ?? []
          };
          case "wallpaper_preview": return galleryNative.preview?.() ?? null;
          case "initial_section": return galleryNative.section ?? null;
          case "menu_icon_preview": return null;
          case "pick_menu_icon": iconPicks.push({ ...args }); if (galleryNative.iconProblem) throw galleryNative.iconProblem; return galleryNative.icon ?? null;
          case "wallpaper_selection": return typeof galleryNative.selection === "function" ? galleryNative.selection() : galleryNative.selection ?? null;
          case "apply_wallpaper": wallpaperCalls.push({ ...args }); return galleryNative.apply?.(args.id);
          case "wallpaper_slideshow": return typeof galleryNative.slideshow === "function" ? galleryNative.slideshow() : galleryNative.slideshow ?? { enabled: false, intervalMinutes: 4 };
          case "set_wallpaper_slideshow": {
            const { progress, ...request } = args;
            slideshowCalls.push(request);
            return galleryNative.setSlideshow?.(request, (value) => progress.onmessage(value)) ?? { ...request };
          }
          case "pick_clock_target": clockPicks.push({ ...args }); return galleryNative.clockTarget ?? null;
          case "default_config": return { ...base, autoHide: false, smartHide: true };
          case "set_config": calls.push({ ...args.patch }); mascotPreviews.push(args.previewMascot ?? false); return save(args.patch);
          case "search_status": return { running: true, hotkey: loaded.search.hotkey, dictionary: true };
          case "suspend_search_hotkey": galleryNative.suspends?.push(args.suspend); return;
          default: throw new Error(`Unexpected native call: ${command}`);
        }
      }
    },
  };
  const modules = new Map();
  function load(filename) {
    if (modules.has(filename)) return modules.get(filename).exports;
    if (filename.endsWith(".json")) return JSON.parse(readFileSync(filename, "utf8"));
    if (/\.(jpg|webp|svg|png)$/.test(filename)) return `file:///${filename.replaceAll("\\", "/")}`;
    const module = { exports: {} };
    modules.set(filename, module);
    compiled.get(filename)((id) => {
      if (id === "react" && (filename === path.join(source, "App.tsx") || gallery && filename === path.join(source, "WallpaperGallery.tsx") || weather && filename === path.join(source, "WeatherSettings.tsx") || section === "searchSection" && filename === path.join(source, "SearchSection.tsx"))) return hooks;
      if (id in mocks) return mocks[id];
      if (!id.startsWith(".")) return require(id);
      const resolved = path.resolve(path.dirname(filename), id);
      return load(compiled.has(`${resolved}.tsx`) ? `${resolved}.tsx` : compiled.has(`${resolved}.ts`) ? `${resolved}.ts` : resolved);
    }, module, module.exports);
    return module.exports;
  }
  const { App } = load(path.join(source, "App.tsx"));
  const { WallpaperGallery } = load(path.join(source, "WallpaperGallery.tsx"));
  const { WeatherSettings } = load(path.join(source, "WeatherSettings.tsx"));
  const { SearchSection } = load(path.join(source, "SearchSection.tsx"));
  function render() {
    stateIndex = refIndex = 0; effects.length = 0;
    return gallery ? WallpaperGallery({ texts: texts[loaded.language], onApplied: (preview) => wallpaperPreviews.push(preview) })
      : weather ? WeatherSettings({ config: loaded, texts: texts[loaded.language], onChange: (patch) => { Object.assign(loaded, patch); calls.push(patch); } })
      : section === "searchSection" ? SearchSection({
          t: texts[loaded.language],
          search: loaded.search,
          onChange: (patch) => { loaded.search = { ...loaded.search, ...patch }; calls.push(patch); },
          flush: async () => true,
        })
      : App();
  }
  function find(predicate) { const node = [...elements(render())].find(predicate); assert.ok(node); return node; }
  return {
    calls, timers, render, module: (name) => load(path.join(source, name)), themes: nativeWindow.themes, wallpaperCalls, wallpaperPreviews, slideshowCalls, clockPicks, mascotPreviews, iconPicks, weatherCalls,
    external(patch) { Object.assign(loaded, patch); },
    async focus() { listeners.get("focus")?.(); await settle(); },
    async weatherTarget() { settingsTarget = "weather"; nativeEvents.get("settings-navigation")?.(); await settle(); },
    async emitNative(event, payload) { nativeEvents.get(event)?.({ payload }); await settle(); },
    async mount() { render(); const cleanup = effects.map((effect) => effect()); await settle(); return () => cleanup.forEach((fn) => fn?.()); },
    change(label, value) { find((node) => node.props.label === label && typeof node.props.onChange === "function").props.onChange(value); },
    button(text) { find((node) => node.type === "button" && node.props.children === text).props.onClick(); },
    input(label, value) { find((node) => node.type === "input" && node.props["aria-label"] === label).props.onChange({ target: { value } }); },
    submit() { find((node) => node.type === "form").props.onSubmit({ preventDefault() { } }); },
    body() { return gallery || weather ? render() : find((node) => node.props.className === "content-body"); },
    fire(delay) { for (const [id, timer] of [...timers]) if (timer.delay === delay) { timers.delete(id); timer.callback(); } },
    async advance(ms) {
      const until = now + ms;
      for (; ;) {
        const next = [...timers].filter(([, timer]) => timer.due <= until).sort((a, b) => a[1].due - b[1].due)[0];
        if (!next) break;
        const [id, timer] = next;
        now = timer.due; timers.delete(id); timer.callback(); await settle();
      }
      now = until;
    },
    async close() { let prevented = false; await close({ preventDefault() { prevented = true; } }); return prevented; },
  };
}

test("desktop previews retry on focus and follow a changed Windows wallpaper", async () => {
  let image = null;
  let reads = 0;
  const view = fixture("dock", {}, undefined, { preview: () => { reads++; return image; } });
  const cleanup = await view.mount();
  try {
    assert.equal(reads, 1);
    assert.ok(!renderToStaticMarkup(view.body()).includes("preview-wallpaper"));
    image = "data:image/png;base64,FIRST";
    await view.focus();
    assert.ok(renderToStaticMarkup(view.body()).includes(image));
    image = "data:image/png;base64,SECOND";
    await view.focus();
    const html = renderToStaticMarkup(view.body());
    assert.ok(html.includes(image));
    assert.ok(!html.includes("base64,FIRST"));
    assert.equal(reads, 3);
    assert.equal(view.timers.size, 0); // No polling while Settings is idle.
  } finally { cleanup(); }
});

test("a pending desktop preview cannot overwrite a new wallpaper chosen in Settings", async () => {
  let finish;
  const view = fixture("appearance", {}, undefined, { preview: () => new Promise((resolve) => { finish = resolve; }) });
  const cleanup = await view.mount();
  try {
    const gallery = [...elements(view.body())].find((node) => typeof node.props.onApplied === "function");
    assert.ok(gallery);
    const chosen = "data:image/png;base64,CHOSEN";
    gallery.props.onApplied(chosen);
    finish("data:image/png;base64,OLD");
    await settle();
    const html = renderToStaticMarkup(view.body());
    assert.ok(html.includes(chosen));
    assert.ok(!html.includes("base64,OLD"));
  } finally { cleanup(); }
});

test("each section renders only its own controls, in every language and visibility state", () => {
  const markers = { appearance: "themeHint", dock: "size", windows: "genie", menubar: "menuBarShow", island: "islandShow", search: "searchEnabledHint", system: "autostart" };
  for (const language of Object.keys(texts)) for (const menuBar of [true, false]) {
    for (const section of Object.keys(markers)) {
      const view = fixture(section, { language, menuBar });
      const body = view.body();
      const html = renderToStaticMarkup(body);
      assert.doesNotMatch(html, /section\s*===|\)\s*:\s*section/);
      for (const [other, key] of Object.entries(markers)) {
        const escaped = renderToStaticMarkup(React.createElement("span", null, texts[language][key])).slice(6, -7);
        // A translated control label can also occur inside another section's hint.
        assert.equal(html.includes(`>${escaped}<`), other === section, `${language}/${section}: ${other}`);
      }
      assert.equal(body.key, section, "navigation resets the scroll container");
    }
  }
});

// Address wallpaper choices by ID, independent of their visual column order.
const wallpaperButtons = (view) => [...elements(view.body())].filter((node) => node.type === "button" && "data-wallpaper-id" in node.props).sort((a, b) => a.props["data-wallpaper-id"] - b.props["data-wallpaper-id"]);

const rotationToggle = (view) => [...elements(view.body())].find((node) => node.props.label === texts.en.wallpaperAutomatic && typeof node.props.onChange === "function");

test("rotation offers exactly 1 through 10 minutes and does not silently change an older Windows interval", async () => {
  for (const language of Object.keys(texts)) {
    const view = fixture("gallery", { language }, undefined, { slideshow: { enabled: true, intervalMinutes: 60 } });
    await view.mount();
    const selector = [...elements(view.body())].find((node) => node.props.label === texts[language].wallpaperInterval && typeof node.props.onChange === "function");
    assert.deepEqual(selector.props.options.map((option) => option.value), Array.from({ length: 10 }, (_, index) => String(index + 1)));
    assert.equal(texts[language].wallpaperIntervalOptions.length, 10);
    assert.ok(selector.props.options.every((option) => option.label.length > 0));
    assert.equal(selector.props.value, "", "an older interval must not be displayed as a different active interval");
    assert.deepEqual(view.slideshowCalls, []);
    view.change(texts[language].wallpaperInterval, "10");
    await settle();
    assert.deepEqual(view.slideshowCalls, [{ enabled: true, intervalMinutes: 10 }]);
  }
});

test("gallery rotation reads Windows on entry and focus without starting timers or changing it", async () => {
  let state = { enabled: true, intervalMinutes: 3 };
  const view = fixture("gallery", {}, undefined, { slideshow: () => state });
  assert.equal(rotationToggle(view).props.checked, undefined);
  const cleanup = await view.mount();
  assert.equal(rotationToggle(view).props.checked, true);
  state = { enabled: false, intervalMinutes: 10 };
  await view.focus();
  assert.equal(rotationToggle(view).props.checked, false);
  assert.deepEqual(view.slideshowCalls, []);
  assert.deepEqual(view.wallpaperCalls, []);
  assert.equal(view.timers.size, 0);
  cleanup();
});

test("preparing rotation serializes rapid changes and only shows the confirmed system state", async () => {
  let finish;
  const view = fixture("gallery", {}, undefined, { setSlideshow: () => new Promise((resolve) => { finish = resolve; }) });
  await view.mount();
  view.change(texts.en.wallpaperAutomatic, true);
  view.change(texts.en.wallpaperAutomatic, true);
  await wallpaperButtons(view)[0].props.onClick();
  assert.deepEqual(view.slideshowCalls, [{ enabled: true, intervalMinutes: 4 }]);
  assert.deepEqual(view.wallpaperCalls, []);
  assert.equal(rotationToggle(view).props.checked, false);
  assert.equal(rotationToggle(view).props.disabled, true);
  assert.ok(wallpaperButtons(view).every((button) => button.props.disabled));
  finish({ enabled: true, intervalMinutes: 4 });
  await settle();
  assert.equal(rotationToggle(view).props.checked, true);
  assert.equal(rotationToggle(view).props.disabled, false);
  assert.equal(view.timers.size, 0);
});

test("rotation failure reads back Windows and offers retry without pretending it was enabled", async () => {
  let fail = true;
  const view = fixture("gallery", {}, undefined, {
    setSlideshow: () => {
      if (fail) throw new Error("offline");
      return { enabled: true, intervalMinutes: 4 };
    }
  });
  await view.mount();
  view.change(texts.en.wallpaperAutomatic, true);
  await settle();
  assert.equal(rotationToggle(view).props.checked, false);
  assert.equal(rotationToggle(view).props.disabled, false);
  assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.wallpaperSlideshowError));
  fail = false;
  view.button(texts.en.saveRetry);
  await settle();
  assert.equal(rotationToggle(view).props.checked, true);
  assert.equal(view.slideshowCalls.length, 2, "retry must repeat the failed operation");
});

test("a confirmed slideshow remains enabled when its auxiliary selection read fails", async () => {
  const view = fixture("gallery", {}, undefined, {
    selection: () => { throw new Error("selection unavailable during transition"); },
  });
  await view.mount();
  view.change(texts.en.wallpaperAutomatic, true);
  await settle();
  assert.equal(rotationToggle(view).props.checked, true);
  assert.ok(!renderToStaticMarkup(view.body()).includes(texts.en.wallpaperSlideshowError));
});

test("a failed command recovered by native readback shows the actual state without a false error", async () => {
  let state = { enabled: false, intervalMinutes: 10 };
  const view = fixture("gallery", {}, undefined, {
    slideshow: () => state,
    setSlideshow: () => { state = { enabled: true, intervalMinutes: 10 }; throw new Error("late verification"); },
  });
  await view.mount();
  view.change(texts.en.wallpaperAutomatic, true);
  await settle();
  assert.equal(rotationToggle(view).props.checked, true);
  assert.ok(!renderToStaticMarkup(view.body()).includes(texts.en.wallpaperSlideshowError));
  assert.equal(view.slideshowCalls.length, 1);
});

test("gallery preparation reports verified image progress and ignores a finished operation's channel", async () => {
  let finish, report;
  const view = fixture("gallery", {}, undefined, {
    setSlideshow: (_, progress) => {
      report = progress;
      return new Promise((resolve) => { finish = resolve; });
    }
  });
  const cleanup = await view.mount();
  view.change(texts.en.wallpaperAutomatic, true);
  report({ completed: 12, total: 24 });
  assert.ok(renderToStaticMarkup(view.body()).includes("12/24"));
  finish({ enabled: true, intervalMinutes: 10 });
  await settle();
  report({ completed: 13, total: 24 });
  assert.ok(!renderToStaticMarkup(view.body()).includes("13/24"));
  assert.equal(view.timers.size, 0);
  cleanup();
});

test("a manual gallery choice stops rotation and an interval change does not change the image", async () => {
  let state = { enabled: true, intervalMinutes: 10 };
  const view = fixture("gallery", {}, undefined, {
    slideshow: () => state,
    setSlideshow: (next) => state = next,
    apply: () => { state = { enabled: false, intervalMinutes: 10 }; },
  });
  await view.mount();
  view.change(texts.en.wallpaperInterval, "3");
  await settle();
  assert.deepEqual(view.slideshowCalls, [{ enabled: true, intervalMinutes: 3 }]);
  assert.deepEqual(view.wallpaperCalls, []);
  await wallpaperButtons(view)[2].props.onClick();
  assert.deepEqual(view.wallpaperCalls, [{ id: 3 }]);
  assert.equal(rotationToggle(view).props.checked, false);
});

test("an unavailable system read keeps rotation unknown and recovers with the retry button", async () => {
  let fail = true;
  const view = fixture("gallery", {}, undefined, {
    slideshow: () => {
      if (fail) throw new Error("COM unavailable");
      return { enabled: false, intervalMinutes: 3 };
    }
  });
  await view.mount();
  assert.equal(rotationToggle(view).props.checked, undefined);
  assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.wallpaperSlideshowError));
  fail = false;
  view.button(texts.en.saveRetry);
  await settle();
  assert.equal(rotationToggle(view).props.checked, false);
  assert.ok(!renderToStaticMarkup(view.body()).includes(texts.en.wallpaperSlideshowError));
  assert.deepEqual(view.slideshowCalls, []);
});

test("a late rotation snapshot cannot override a newer manual wallpaper choice", async () => {
  let finish;
  let reads = 0;
  const view = fixture("gallery", {}, undefined, {
    slideshow: () => ++reads === 1
      ? new Promise((resolve) => { finish = resolve; })
      : { enabled: false, intervalMinutes: 3 }
  });
  await view.mount();
  await wallpaperButtons(view)[2].props.onClick();
  finish({ enabled: true, intervalMinutes: 10 });
  await settle();
  assert.equal(rotationToggle(view).props.checked, false);
});

test("the gallery bundles only offline previews and appears only inside Appearance", () => {
  for (const language of Object.keys(texts)) {
    assert.equal(texts[language].wallpaperNames.length, wallpaperCount);
    for (const section of ["appearance", "dock", "windows", "menubar", "island", "system"]) {
      const view = fixture(section, { language });
      const html = renderToStaticMarkup(view.body());
      assert.equal((html.match(/class="wallpaper-choice"/g) ?? []).length, section === "appearance" ? wallpaperCount : 0);
      if (section === "appearance") {
        assert.equal((html.match(/loading="lazy"/g) ?? []).length, wallpaperCount);
        assert.doesNotMatch(html, /https?:\/\//, "opening the gallery never loads remote images");
      }
      assert.deepEqual(view.wallpaperCalls, [], "rendering must never change the desktop");
    }
  }
});

test("wallpapers follow the Windows selection and serialize rapid clicks until success", async () => {
  let finish;
  const view = fixture("gallery", {}, undefined, {
    selection: 3, apply: () => new Promise((resolve) => { finish = resolve; }),
  });
  const unmount = await view.mount();
  try {
    assert.equal(wallpaperButtons(view).find((button) => button.props["aria-pressed"]).props["data-wallpaper-id"], 3);
    const buttons = wallpaperButtons(view);
    const operation = buttons[3].props.onClick();
    await buttons[4].props.onClick(); // Simulate a second click before React repaints.
    assert.deepEqual(view.wallpaperCalls, [{ id: 4 }]);
    assert.ok(wallpaperButtons(view).every((button) => button.props.disabled));
    assert.equal(view.wallpaperPreviews.length, 0);
    finish(); await operation; await settle();
    assert.equal(wallpaperButtons(view).find((button) => button.props["aria-pressed"]).props["data-wallpaper-id"], 4);
    assert.equal(view.wallpaperPreviews.length, 1);
    assert.ok(wallpaperButtons(view).every((button) => !button.props.disabled));
  } finally { unmount(); }
});

test("a rejected wallpaper change preserves the previous selection and can be retried", async () => {
  let reject = true;
  const view = fixture("gallery", {}, undefined, {
    selection: 2, apply: async () => { if (reject) throw new Error("Windows denied the change"); },
  });
  const unmount = await view.mount();
  try {
    await wallpaperButtons(view)[8].props.onClick();
    assert.equal(wallpaperButtons(view).find((button) => button.props["aria-pressed"]).props["data-wallpaper-id"], 2);
    assert.equal(view.wallpaperPreviews.length, 0);
    assert.match(renderToStaticMarkup(view.body()), /role="alert"/);
    assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.wallpaperApplyError));
    reject = false;
    await wallpaperButtons(view)[8].props.onClick();
    assert.doesNotMatch(renderToStaticMarkup(view.body()), /role="alert"/);
    assert.equal(wallpaperButtons(view).find((button) => button.props["aria-pressed"]).props["data-wallpaper-id"], 9);
    assert.deepEqual(view.wallpaperCalls, [{ id: 9 }, { id: 9 }]);
  } finally { unmount(); }
});

test("a late initial wallpaper read cannot overwrite an explicit successful choice", async () => {
  let read;
  const view = fixture("gallery", {}, undefined, { selection: () => new Promise((resolve) => { read = resolve; }) });
  const unmount = await view.mount();
  try {
    await wallpaperButtons(view)[11].props.onClick();
    read(1); await settle();
    assert.equal(wallpaperButtons(view).find((button) => button.props["aria-pressed"]).props["data-wallpaper-id"], 12);
    assert.deepEqual(view.wallpaperCalls, [{ id: 12 }]);
  } finally { unmount(); }
});

test("Bluetooth has no duplicate setting even with an old saved visibility override", () => {
  for (const language of Object.keys(texts)) for (const menuBarBluetooth of [false, true]) {
    const view = fixture("menubar", { language, menuBar: true, menuBarBluetooth });
    assert.doesNotMatch(renderToStaticMarkup(view.body()), /Bluetooth/i);
  }
});

test("retired Windows status-item overrides expose no controls and create no save", async () => {
  for (const language of Object.keys(texts)) for (const old of [null, false, true]) {
    const view = fixture("menubar", {
      language, menuBarSearch: old, menuBarTaskView: old,
      menuBarWidgets: old, menuBarBatteryPercent: old, menuBarIconAnimation: old
    });
    const unmount = await view.mount();
    try {
      const controls = [...elements(view.body())].filter((node) => "checked" in node.props);
      assert.deepEqual(controls.map((node) => node.props.label), [texts[language].menuBarShow,
      texts[language].menuBarMusic, texts[language].aiUsage,
      texts[language].accessoryBattery, texts[language].menuBarSystemMonitor,
      texts[language].menuBarNotifications, texts[language].menuBarAllDisplays,
      texts[language].menuBarDimInactive,
      texts[language].menuBarLocalMusic,
      texts[language].menuBarCircle, texts[language].menuBarCircleMenu,
      texts[language].menuBarCircleExtraActions]);
      const island = fixture("island", {
        language, menuBarMusic: true, aiUsage: true, menuBarSearch: old, menuBarTaskView: old,
        menuBarWidgets: old, menuBarBatteryPercent: old, menuBarIconAnimation: old, menuBarIslandShadow: old
      });
      assert.deepEqual([...elements(island.body())].filter((node) => "checked" in node.props).map((node) => node.props.label),
        [texts[language].islandShow, texts[language].menuBarIslandAiNotices, texts[language].menuBarShelf, texts[language].menuBarUsageSeparate, texts[language].islandHoverExpand,
        texts[language].musicVisualizer, texts[language].menuBarIslandMerged, texts[language].menuBarIslandCoverTint, texts[language].menuBarIslandDarkPopups, texts[language].menuBarUsagePercent, texts[language].menuBarUsageWeekly, texts[language].menuBarUsageManualSpacing]);
      view.fire(32);
      await settle();
      assert.deepEqual(view.calls, []);
      assert.equal(await view.close(), false);
    } finally { unmount(); }
  }
});

test("menu bar extras keep their defaults and each saves only its own choice", async () => {
  const view = fixture("menubar");
  const unmount = await view.mount();
  try {
    const checked = (label) => [...elements(view.body())].find((node) =>
      node.props.label === label && "checked" in node.props).props.checked;
    for (const key of ["menuBarCircle", "menuBarCircleMenu"]) {
      const text = texts.en[key];
      assert.equal(checked(text), true, key);
      view.change(text, false);
      view.fire(32);
      await settle();
      assert.deepEqual(view.calls.at(-1), { [key]: false });
    }
    const extraKey = "menuBarCircleExtraActions";
    const extraText = texts.en[extraKey];
    assert.equal(checked(extraText), false, extraKey);
    view.change(extraText, true);
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls.at(-1), { [extraKey]: true });
  } finally { unmount(); }
});

test("the Island section explains what it needs instead of going blank", () => {
  for (const language of Object.keys(texts)) for (const menuBar of [false, true])
    for (const menuBarMusic of [false, true]) for (const aiUsage of [false, true])
      for (const menuBarIslandStyle of ["notch", "bubble"]) {
        const t = texts[language];
        const view = fixture("island", { language, menuBar, menuBarMusic, aiUsage, menuBarIslandStyle });
        const nodes = [...elements(view.body())];
        const shown = menuBar && (menuBarMusic || aiUsage);
        assert.equal(nodes.some((node) => node.props.children === t.islandNeeds), !shown);
        const row = (label) => nodes.find((node) => node.props.label === label && "open" in node.props);
        const open = (label) => row(label).props.open;
        assert.deepEqual(nodes.filter((node) => node.props.title).map((node) => node.props.title),
          shown ? [t.groupBehavior, t.appearance] : [t.groupBehavior]);
        if (shown) {
          assert.equal(open(t.islandStyle), true);
        } else {
          assert.equal(row(t.islandStyle), undefined);
        }
        assert.equal(open(t.islandHoverExpand), shown);
        assert.equal(open(t.musicVisualizer), menuBar && menuBarMusic);
        // The Claude notices need only the menu bar.
        assert.equal(open(t.menuBarIslandAiNotices), menuBar);
        // So does the shelf: files can be dropped on the bar without an island.
        assert.equal(open(t.menuBarShelf), menuBar);
      }
});

test("the AI usage controls show only where they apply, with or without the island", () => {
  const t = texts.en;
  for (const menuBar of [false, true]) for (const aiUsage of [false, true])
    for (const menuBarIsland of [false, true]) for (const menuBarUsageSeparate of [false, true])
      for (const menuBarUsageGrouping of ["together", "capsules"])
        for (const menuBarUsageGauge of ["classic", "ring", "border"]) {
          const config = {
            menuBar, aiUsage, menuBarMusic: true, menuBarIsland,
            menuBarUsageSeparate, menuBarUsageGrouping, menuBarUsageGauge
          };
          const state = JSON.stringify(config);
          const view = fixture("island", config);
          const nodes = [...elements(view.body())];
          const row = (label) => nodes.find((node) => node.props.label === label && "open" in node.props);
          const open = (label) => Boolean(row(label)?.props.open);
          const available = menuBar && aiUsage;
          const separate = available && menuBarUsageSeparate;
          const islandShown = menuBar && menuBarIsland;
          assert.equal(open(t.menuBarUsageSeparate), available, state);
          assert.equal(open(t.menuBarUsagePosition), separate, state);
          assert.equal(open(t.menuBarUsageGrouping), separate, state);
          assert.equal(open(t.menuBarUsageGauge), available && (separate || islandShown), state);
          assert.equal(nodes.some((node) => node.props.title === t.appearance), islandShown || separate, state);
          if (open(t.menuBarUsageGauge)) {
            const gauge = nodes.find((node) => node.props.label === t.menuBarUsageGauge && "options" in node.props);
            const border = separate && menuBarUsageGrouping === "capsules";
            assert.deepEqual(gauge.props.options.map((option) => option.value),
              border ? ["classic", "ring", "border"] : ["classic", "ring"], state);
            assert.equal(gauge.props.value, menuBarUsageGauge === "border" && !border ? "classic" : menuBarUsageGauge, state);
          }
          assert.deepEqual(view.calls, [], state);
        }
});

test("the AI usage choices start separate off, on the right, together and classic, and each saves only itself", async () => {
  const t = texts.en;
  const view = fixture("island", { aiUsage: true, menuBarUsagePosition: "auto" });
  const unmount = await view.mount();
  try {
    const control = (label) => [...elements(view.body())].find((node) =>
      node.props.label === label && typeof node.props.onChange === "function");
    const change = async (label, value, patch) => {
      view.change(label, value);
      view.fire(32);
      await settle();
      assert.deepEqual(view.calls.at(-1), patch);
    };
    assert.equal(control(t.menuBarUsageSeparate).props.checked, false);
    assert.equal(control(t.menuBarUsageGauge).props.value, "classic");
    await change(t.menuBarUsageSeparate, true, { menuBarUsageSeparate: true });
    assert.equal(control(t.menuBarUsagePosition).props.value, "right");
    assert.equal(control(t.menuBarUsageGrouping).props.value, "together");
    await change(t.menuBarUsagePosition, "left", { menuBarUsagePosition: "left" });
    await change(t.menuBarUsageGrouping, "capsules", { menuBarUsageGrouping: "capsules" });
    await change(t.menuBarUsageGauge, "border", { menuBarUsageGauge: "border" });
    const html = renderToStaticMarkup(view.body());
    assert.equal((html.match(/class="gauge-rim"/g) ?? []).length, 1, "only the border preview draws a rim");
    // Back in one capsule the border no longer applies, but stays saved.
    await change(t.menuBarUsageGrouping, "together", { menuBarUsageGrouping: "together" });
    assert.equal(control(t.menuBarUsageGauge).props.value, "classic");
    await change(t.menuBarUsageGrouping, "capsules", { menuBarUsageGrouping: "capsules" });
    assert.equal(control(t.menuBarUsageGauge).props.value, "border");
  } finally { unmount(); }
});

test("percentage design previews match the dock order and shape in notch and capsule modes", () => {
  const snippet = (html, gauge) => {
    const start = html.indexOf(`data-gauge="${gauge}"`);
    assert.notEqual(start, -1, `missing preview for ${gauge}`);
    const end = html.indexOf('</span></span>', start);
    return html.slice(start, end);
  };
  const notchHtml = renderToStaticMarkup(fixture("island", {
    menuBar: true, aiUsage: true, menuBarIsland: true, menuBarIslandStyle: "notch", menuBarUsageSeparate: false,
  }).body());
  const notchClassic = snippet(notchHtml, "classic");
  assert.match(notchHtml, /class="island-notch gauge-notch" data-gauge="classic"/);
  assert.ok(
    notchClassic.indexOf("<img ") < notchClassic.indexOf("<b>40%</b>")
    && notchClassic.indexOf("<b>40%</b>") < notchClassic.indexOf('class="bar-ring"'),
    "notch classic shows logo, percentage, then ring",
  );
  const notchRing = snippet(notchHtml, "ring");
  assert.match(notchHtml, /class="island-notch gauge-notch" data-gauge="ring"/);
  assert.equal(notchRing.includes("<img "), false, "ring omits provider logo");
  assert.ok(
    notchRing.indexOf('class="bar-ring"') < notchRing.indexOf("<b>40%</b>"),
    "ring shows circle before percentage, matching the dock",
  );

  for (const config of [
    { menuBar: true, aiUsage: true, menuBarIsland: true, menuBarIslandStyle: "bubble", menuBarUsageSeparate: false },
    { menuBar: true, aiUsage: true, menuBarIsland: true, menuBarIslandStyle: "notch", menuBarUsageSeparate: true, menuBarUsageGrouping: "capsules" },
  ]) {
    const html = renderToStaticMarkup(fixture("island", config).body());
    const classic = snippet(html, "classic");
    assert.match(html, /class="island-bubble gauge-capsule" data-gauge="classic"/);
    assert.equal(classic.includes('class="bar-ring"'), false, "capsule classic omits the ring");
    assert.ok(classic.indexOf("<img ") < classic.indexOf("<b>40%</b>"), "capsule classic shows logo then percentage");
    const ring = snippet(html, "ring");
    assert.equal(ring.includes("<img "), false, "capsule ring omits provider logo");
    assert.ok(ring.indexOf('class="bar-ring"') < ring.indexOf("<b>40%</b>"), "capsule ring shows circle before percentage");
  }
});

test("the AI spacing sliders show only when adjusted by hand, and each choice saves only itself", async () => {
  const t = texts.en;
  const sliders = [t.menuBarUsageSpacing, t.menuBarUsageInnerSpacing];
  const open = (view, label) => Boolean([...elements(view.body())].find((node) =>
    node.props.label === label && "open" in node.props)?.props.open);
  for (const menuBar of [false, true]) for (const aiUsage of [false, true])
    for (const menuBarIsland of [false, true]) for (const menuBarUsageSeparate of [false, true])
      for (const menuBarUsageManualSpacing of [false, true]) {
        const config = { menuBar, aiUsage, menuBarMusic: true, menuBarIsland, menuBarUsageSeparate, menuBarUsageManualSpacing };
        const state = JSON.stringify(config);
        const view = fixture("island", config);
        const shown = menuBar && aiUsage && (menuBarUsageSeparate || menuBarIsland);
        assert.equal(open(view, t.menuBarUsageManualSpacing), shown, state);
        for (const label of sliders) assert.equal(open(view, label), shown && menuBarUsageManualSpacing, state);
      }
  const view = fixture("island", { aiUsage: true });
  const unmount = await view.mount();
  try {
    const control = (label) => [...elements(view.body())].find((node) =>
      node.props.label === label && typeof node.props.onChange === "function");
    const change = async (label, value, patch) => {
      view.change(label, value);
      view.fire(32);
      await settle();
      assert.deepEqual(view.calls.at(-1), patch);
    };
    assert.equal(control(t.menuBarUsageManualSpacing).props.checked, false);
    await change(t.menuBarUsageManualSpacing, true, { menuBarUsageManualSpacing: true });
    for (const [label, value, min, max] of [[t.menuBarUsageSpacing, 16, 0, 48], [t.menuBarUsageInnerSpacing, 6, 0, 24]]) {
      const { props } = control(label);
      assert.deepEqual([props.value, props.min, props.max], [value, min, max], label);
    }
    await change(t.menuBarUsageSpacing, 48, { menuBarUsageSpacing: 48 });
    await change(t.menuBarUsageInnerSpacing, 0, { menuBarUsageInnerSpacing: 0 });
  } finally { unmount(); }
});

test("the player design and the merged island show only where they apply, and each saves only itself", async () => {
  const t = texts.en;
  const row = (view, label) => [...elements(view.body())].find((node) => node.props.label === label && "open" in node.props);
  for (const menuBar of [false, true]) for (const menuBarMusic of [false, true]) for (const aiUsage of [false, true])
    for (const menuBarIsland of [false, true]) for (const menuBarUsageSeparate of [false, true])
      for (const menuBarIslandStyle of [undefined, "notch", "bubble"]) {
        const config = { menuBar, menuBarMusic, aiUsage, menuBarIsland, menuBarUsageSeparate, menuBarIslandStyle };
        const state = JSON.stringify(config);
        const view = fixture("island", config);
        const player = menuBar && menuBarMusic && menuBarIsland;
        const islandShown = menuBar && (menuBarMusic || aiUsage) && menuBarIsland;
        const usageSeparate = menuBar && aiUsage && menuBarUsageSeparate;
        assert.equal(Boolean(row(view, t.menuBarPlayerStyle)?.props.open), player, state);
        assert.equal(Boolean(row(view, t.menuBarIslandMerged)?.props.open), islandShown && menuBarIslandStyle !== "bubble", state);
        assert.equal(Boolean(row(view, t.menuBarIslandDarkPopups)?.props.open), islandShown || usageSeparate, state);
      }
  const view = fixture("island", { menuBarMusic: true, aiUsage: true });
  const unmount = await view.mount();
  try {
    const control = (label) => [...elements(view.body())].find((node) =>
      node.props.label === label && typeof node.props.onChange === "function");
    assert.equal(control(t.menuBarPlayerStyle).props.value, "classic");
    assert.deepEqual(control(t.menuBarPlayerStyle).props.options.map((option) => option.value), ["classic", "card"]);
    assert.equal(control(t.menuBarIslandMerged).props.checked, false);
    assert.equal(control(t.menuBarIslandDarkPopups).props.checked, true);
    assert.equal(control(t.menuBarIslandAiNotices).props.checked, true);
    assert.equal(control(t.menuBarShelf).props.checked, false);
    for (const [label, value, patch] of [
      [t.menuBarPlayerStyle, "card", { menuBarPlayerStyle: "card" }],
      [t.menuBarIslandMerged, true, { menuBarIslandMerged: true }],
      [t.menuBarIslandDarkPopups, false, { menuBarIslandDarkPopups: false }],
      [t.menuBarIslandAiNotices, true, { menuBarIslandAiNotices: true }],
      [t.menuBarShelf, true, { menuBarShelf: true }],
    ]) {
      view.change(label, value);
      view.fire(32);
      await settle();
      assert.deepEqual(view.calls.at(-1), patch);
    }
  } finally { unmount(); }
});

test("music visualizer previews only the equalizer bars and follows the toggle", () => {
  for (const style of ["notch", "bubble"]) for (const enabled of [false, true]) {
    const html = renderToStaticMarkup(fixture("island", {
      menuBar: true,
      menuBarMusic: true,
      menuBarIslandStyle: style,
      menuBarMusicVisualizer: enabled,
    }).body());
    const preview = html.match(/<span class="preview-visualizer"[^>]*>(.*?)<\/span><\/span>/)?.[1];
    assert.equal(preview, '<span class="viz-bars"><i></i><i></i><i></i><i></i>', "only the bars, no title or artwork");
    assert.equal(/class="preview-visualizer" data-on=""/.test(html), enabled);
  }
});

test("the menu bar icon starts as Windows and a refused picture says why without saving", async () => {
  const native = { icon: "C:\\kept\\icon-1.png" };
  const view = fixture("menubar", {}, async () => { }, native);
  const unmount = await view.mount();
  try {
    const style = () => [...elements(view.body())].find((node) =>
      node.props.label === texts.en.menuBarIconStyle && "options" in node.props);
    // The clock has a button of the same name above it.
    const choose = () => [...elements(view.body())].filter((node) => node.type === "button"
      && node.props.children === texts.en.menuBarIconChoose).at(-1).props.onClick();
    assert.equal(style().props.value, "windows");
    assert.deepEqual(style().props.options.map((option) => option.value), ["ring", "windows", "macos", "custom"]);
    assert.equal(style().props.columns, 4);
    const rules = () => renderToStaticMarkup(view.body());
    assert.ok(rules().includes("up to 1 MB"), "the size and format rules are shown");
    view.change(texts.en.menuBarIconStyle, "custom");
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls.at(-1), { menuBarIcon: "custom" });
    choose();
    await settle();
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls.at(-1), { menuBarIconFile: native.icon });
    const saved = view.calls.length;
    for (const [code, key] of [["square", "menuBarIconNotSquare"], ["size", "menuBarIconTooBig"], ["unknown", "menuBarIconSaveFailed"]]) {
      native.iconProblem = code;
      choose();
      await settle();
      assert.ok(rules().includes(texts.en[key]), code);
    }
    view.fire(32);
    await settle();
    assert.equal(view.calls.length, saved);
    assert.equal(view.iconPicks.at(-1).current, native.icon);
  } finally { unmount(); }
});

test("the notifications button is on by default and the clock target can be chosen and reset", async () => {
  const picked = "C:\\Apps\\Calendar.lnk";
  const native = { clockTarget: picked };
  const view = fixture("menubar", { menuBarNotifications: undefined, menuBarClockTarget: undefined }, async () => { }, native);
  const bell = () => [...elements(view.body())].find((node) =>
    node.props.label === texts.en.menuBarNotifications && "checked" in node.props).props.checked;
  const markup = () => renderToStaticMarkup(view.body());
  const unmount = await view.mount();
  try {
    assert.equal(bell(), true);
    assert.match(markup(), new RegExp(texts.en.clockTargetDefault));
    assert.doesNotMatch(markup(), new RegExp(texts.en.clockTargetReset));
    view.change(texts.en.menuBarNotifications, false);
    view.fire(32);
    await settle();
    assert.equal(bell(), false);
    assert.deepEqual(view.calls, [{ menuBarNotifications: false }]);

    view.button(texts.en.clockTargetChoose);
    await settle();
    view.fire(32);
    await settle();
    assert.deepEqual(view.clockPicks, [{ current: null, apps: texts.en.clockTargetApps, all: texts.en.clockTargetAllFiles }]);
    assert.deepEqual(view.calls.at(-1), { menuBarClockTarget: picked });
    assert.ok(markup().includes(picked));

    // Cancelling the dialog changes nothing.
    native.clockTarget = null;
    view.button(texts.en.clockTargetChoose);
    await settle();
    view.fire(32);
    await settle();
    assert.equal(view.calls.length, 2);
    assert.equal(view.clockPicks.at(-1).current, picked);

    view.button(texts.en.clockTargetReset);
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls.at(-1), { menuBarClockTarget: null });
    assert.match(markup(), new RegExp(texts.en.clockTargetDefault));
  } finally { unmount(); }
});

test("other workspaces are opt-in and save without changing other window preferences", async () => {
  const view = fixture("windows", { showOtherWorkspaces: undefined });
  const checked = () => [...elements(view.body())].find((node) =>
    node.props.label === texts.en.showOtherWorkspaces && "checked" in node.props).props.checked;
  const unmount = await view.mount();
  try {
    assert.equal(checked(), false);
    view.change(texts.en.showOtherWorkspaces, true);
    view.fire(32);
    await settle();
    assert.equal(checked(), true);
    assert.deepEqual(view.calls, [{ showOtherWorkspaces: true }]);
    view.change(texts.en.showOtherWorkspaces, false);
    view.fire(32);
    await settle();
    assert.equal(checked(), false);
    assert.deepEqual(view.calls.at(-1), { showOtherWorkspaces: false });
  } finally { unmount(); }
});

test("click shows the windows by default and saves the macOS choice", async () => {
  const view = fixture("windows", { clickShowsWindows: undefined });
  const checked = () => [...elements(view.body())].find((node) =>
    node.props.label === texts.en.clickShowsWindows && "checked" in node.props).props.checked;
  const unmount = await view.mount();
  try {
    assert.equal(checked(), true);
    view.change(texts.en.clickShowsWindows, false);
    view.fire(32);
    await settle();
    assert.equal(checked(), false);
    assert.deepEqual(view.calls, [{ clickShowsWindows: false }]);
  } finally { unmount(); }
});

test("one choice of three pictures preserves legacy modes and saves exclusive choices atomically", async () => {
  const modes = [
    [false, false, "visible"], [true, false, "automatic"],
    [false, true, "intelligent"], [true, true, "automatic"],
  ];
  for (const language of Object.keys(texts)) for (const [autoHide, smartHide, selected] of modes) {
    const view = fixture("dock", { language, autoHide, smartHide });
    const unmount = await view.mount();
    const selector = () => [...elements(view.body())].find((node) =>
      node.props.label === texts[language].dockHidingMode && "value" in node.props);
    try {
      assert.equal(selector().props.value, selected);
      assert.deepEqual(selector().props.options.map((option) => option.value), ["visible", "automatic", "intelligent"]);
      assert.deepEqual(view.calls, [], "opening Settings must not normalize saved preferences");
      const controls = [...elements(view.body())];
      assert.ok(!controls.some((node) => node.props.label === texts[language].dockHidingMode && "checked" in node.props));
      for (const mode of ["intelligent", "automatic", "visible"]) {
        view.change(texts[language].dockHidingMode, mode);
        view.fire(32);
        await settle();
        assert.equal(selector().props.value, mode);
        assert.deepEqual(view.calls.at(-1), { autoHide: mode === "automatic", smartHide: mode === "intelligent" });
        const html = renderToStaticMarkup(view.body());
        // One radio group, each mode drawn rather than described.
        assert.equal(html.match(/data-target="dock"/g)?.length, 3);
        assert.ok(html.includes(`checked="" value="${mode}"`));
      }
    } finally { unmount(); }
  }
});

test("reset selects the new intelligent default without changing pinned apps", async () => {
  const view = fixture("system", { autoHide: true, smartHide: false });
  const unmount = await view.mount();
  try {
    view.button(texts.en.resetButton);
    view.button(texts.en.resetConfirm);
    await settle();
    view.fire(32);
    await settle();
    assert.equal(view.calls.at(-1).autoHide, false);
    assert.equal(view.calls.at(-1).smartHide, true);
    assert.ok(!("pinned" in view.calls.at(-1)));
  } finally { unmount(); }
});

test("Santa is the default mascot, all saved choices stay available, and the picker follows visibility", async () => {
  const picker = (view) => [...elements(view.body())].find((node) =>
    node.props.label === texts.en.mascotCharacter && "value" in node.props);
  const off = fixture("dock", { mascot: false, mascotCharacter: undefined });
  const unmountOff = await off.mount();
  try {
    // Folded away (inert) while the mascot is off.
    const folded = [...elements(off.body())].find((node) =>
      node.props.label === texts.en.mascotCharacter && "open" in node.props);
    assert.equal(folded.props.open, false);
  } finally { unmountOff(); }
  const view = fixture("dock", { mascot: true, mascotCharacter: undefined });
  const unmount = await view.mount();
  try {
    assert.equal(picker(view).props.columns, 4);
    assert.equal(picker(view).props.value, "santa");
    assert.deepEqual(picker(view).props.options.map((option) => option.value), ["santa", "crab", "cat", "fox", "capybara", "mochi", "girl"]);
    // The break reminder is off unless chosen.
    const reminder = [...elements(view.body())].find((node) =>
      node.props.label === texts.en.mascotBreak && "checked" in node.props);
    assert.equal(reminder.props.checked, false);
    const companion = [...elements(view.body())].find((node) =>
      node.props.label === texts.en.mascotAlwaysVisible && "checked" in node.props);
    // On by default, as in the dock.
    assert.equal(companion.props.checked, true);
    view.change(texts.en.mascotCharacter, "cat");
    view.change(texts.en.mascotAlwaysVisible, false);
    view.change(texts.en.mascotBreak, true);
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls, [{ mascotCharacter: "cat", mascotAlwaysVisible: false, mascotBreakReminder: true }]);
  } finally { unmount(); }
});

test("mascot selections and reselects request one preview of the latest choice only", async () => {
  const view = fixture("dock", { mascot: true, mascotCharacter: "crab" });
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.mascotPreviews, [], "opening Settings must not play a preview");
    view.change(texts.en.mascotCharacter, "cat");
    view.change(texts.en.mascotCharacter, "santa");
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ mascotCharacter: "santa" }]);
    assert.deepEqual(view.mascotPreviews, [true]);
    const picker = [...elements(view.body())].find((node) =>
      node.props.label === texts.en.mascotCharacter && "onReselect" in node.props);
    picker.props.onReselect("santa");
    view.fire(32); await settle();
    assert.deepEqual(view.mascotPreviews, [true, true]);
    view.change(texts.en.mascotBreak, true);
    view.fire(32); await settle();
    assert.deepEqual(view.mascotPreviews, [true, true, false]);
  } finally { unmount(); }
});

test("a failed mascot save retries its preview with the newer selected character", async () => {
  let fail = true;
  const view = fixture("dock", { mascot: true, mascotCharacter: "crab" }, async () => {
    if (fail) throw new Error("fixture write failure");
  });
  const unmount = await view.mount();
  try {
    view.change(texts.en.mascotCharacter, "cat");
    view.fire(32); await settle();
    fail = false;
    view.change(texts.en.mascotCharacter, "girl");
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ mascotCharacter: "cat" }, { mascotCharacter: "girl" }]);
    assert.deepEqual(view.mascotPreviews, [true, true]);
  } finally { unmount(); }
});

test("menu bar visibility is one choice of three, like the dock's", async () => {
  const view = fixture("menubar");
  const unmount = await view.mount();
  try {
    const select = [...elements(view.body())].find((node) =>
      node.props.label === texts.en.menuBarHidingMode && "value" in node.props);
    assert.equal(select.props.value, "visible");
    view.change(texts.en.menuBarHidingMode, "intelligent");
    view.change(texts.en.menuBarHidingMode, "automatic");
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls, [{ menuBarAutoHide: true, menuBarSmartHide: false }]);
  } finally { unmount(); }
});

test("continuous slider movement reaches the Dock before dragging stops", async () => {
  const view = fixture("dock");
  const unmount = await view.mount();
  try {
    for (let size = 49; size <= 80; size++) {
      view.change(texts.en.size, size);
      await view.advance(10);
      if (size === 60) assert.ok(view.calls.length >= 2, "continuous input must not postpone every save");
    }
    await view.advance(60);
    assert.equal(view.calls.at(-1).iconSize, 80);
    assert.ok(view.calls.length < 32, "coalesce intermediate values instead of writing every input");
    assert.equal(view.timers.size, 0, "no periodic work after dragging ends");
  } finally { unmount(); }
});

test("failed writes remain retryable and prevent closing until saved", async () => {
  let fail = true;
  const view = fixture("menubar", {}, async () => { if (fail) throw new Error("disk busy"); });
  const unmount = await view.mount();
  try {
    view.change(texts.en.menuBarMusic, false);
    view.fire(32);
    await settle();
    assert.equal(await view.close(), true);
    assert.equal(view.calls.length, 2);
    assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.saveError));
    assert.ok(renderToStaticMarkup(view.body()).includes("disk busy"));
    assert.ok(renderToStaticMarkup(view.body()).includes("<details>"), "technical details stay collapsed");
    fail = false;
    view.button(texts.en.saveRetry);
    await settle();
    assert.equal(await view.close(), false);
    assert.deepEqual(view.calls, Array(3).fill({ menuBarMusic: false }));
    assert.ok(!renderToStaticMarkup(view.body()).includes(texts.en.saveError));
  } finally { unmount(); }
});

test("a queued newer choice wins over an earlier failed write", async () => {
  let rejectFirst;
  const view = fixture("menubar", {}, () => view.calls.length === 1
    ? new Promise((_, reject) => { rejectFirst = reject; }) : Promise.resolve());
  const unmount = await view.mount();
  try {
    view.change(texts.en.menuBarMusic, false);
    view.fire(32);
    await settle();
    view.change(texts.en.menuBarMusic, true);
    view.change(texts.en.aiUsage, false);
    view.fire(32);
    rejectFirst(new Error("disk busy"));
    await settle();
    assert.deepEqual(view.calls, [{ menuBarMusic: false }, { menuBarMusic: true, aiUsage: false }]);
    assert.equal(await view.close(), false);
    assert.equal(view.calls.length, 2, "the obsolete value must not be replayed on close");
  } finally { unmount(); }
});

test("confirming reset cancels its old confirmation timer", async () => {
  const view = fixture("system");
  const unmount = await view.mount();
  try {
    view.button(texts.en.resetButton);
    assert.equal([...view.timers.values()].filter((timer) => timer.delay === 4000).length, 1);
    view.button(texts.en.resetConfirm);
    assert.equal([...view.timers.values()].filter((timer) => timer.delay === 4000).length, 0);
    await settle();
    view.button(texts.en.resetButton);
    assert.equal([...view.timers.values()].filter((timer) => timer.delay === 4000).length, 1);
  } finally { unmount(); }
});

test("Dock display, edge and window distance choices save independently and allow 24px icons", async () => {
  const displays = [
    { id: "monitor-a", name: "Panel", width: 1920, height: 1080, primary: true },
    { id: "monitor-b", name: "External", width: 2560, height: 1440, primary: false },
  ];
  const view = fixture("dock", { dockMonitor: null, dockEdgeGap: 8 }, undefined, { displays });
  const cleanup = await view.mount();
  try {
    const html = renderToStaticMarkup(view.body());
    assert.ok(html.includes("External"));
    assert.ok(html.includes('min="24"'));
    view.change(texts.en.dockMonitor, "monitor-b");
    view.change(texts.en.dockEdgeGap, 32);
    view.change(texts.en.dockWindowGap, 0);
    view.change(texts.en.size, 24);
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ dockAllDisplays: false, dockMonitor: "monitor-b", dockEdgeGap: 32, dockWindowGap: 0, iconSize: 24 }]);
    view.change(texts.en.dockMonitor, "");
    view.fire(32); await settle();
    assert.deepEqual(view.calls.at(-1), { dockAllDisplays: false, dockMonitor: null });
  } finally { cleanup(); }
});

test("a disconnected Dock display stays selected and refreshes only on focus", async () => {
  let connected = [];
  let reads = 0;
  const view = fixture("dock", { dockMonitor: "monitor-b", dockEdgeGap: 8 }, undefined,
    { displays: () => { reads++; return connected; } });
  const cleanup = await view.mount();
  try {
    assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.dockMonitorDisconnected));
    connected = [{ id: "MONITOR-B", name: "External", width: 2560, height: 1440, primary: true }];
    await view.focus();
    const html = renderToStaticMarkup(view.body());
    assert.ok(!html.includes(texts.en.dockMonitorDisconnected));
    const select = [...elements(view.body())].find((node) => node.props.label === texts.en.dockMonitor && node.props.options);
    assert.equal(select?.props.value, "MONITOR-B");
    assert.deepEqual(view.calls, []);
    assert.equal(reads, 2);
    assert.equal(view.timers.size, 0);
  } finally { cleanup(); }
});

test("missing dock animation speed defaults to fast", async () => {
  const view = fixture("dock", { autoHide: true, dockAutoHideSpeed: undefined });
  const unmount = await view.mount();
  try {
    const speed = [...elements(view.body())].find((node) => node.props.label === texts.en.dockAutoHideSpeed && "value" in node.props);
    assert.equal(speed.props.value, "fast");
  } finally { unmount(); }
});

test("window previews default to multiple windows and preserve a saved choice", async () => {
  const previewChoice = (view) => [...elements(view.body())].find((node) =>
    node.type.name === "VisualChoices" && node.props.label === texts.en.windowPreviews)?.props.value;
  const fresh = fixture("windows", { windowPreviews: undefined });
  const unmountFresh = await fresh.mount();
  try { assert.equal(previewChoice(fresh), "multiple"); }
  finally { unmountFresh(); }

  const saved = fixture("windows", { windowPreviews: "always" });
  const unmountSaved = await saved.mount();
  try { assert.equal(previewChoice(saved), "always"); }
  finally { unmountSaved(); }
});

test("dock shimmer can be disabled without changing other dock choices", async () => {
  const view = fixture("dock", { dockShimmer: true });
  const unmount = await view.mount();
  try {
    const shimmer = [...elements(view.body())].find((node) =>
      node.props.label === texts.en.dockShimmer && "checked" in node.props);
    assert.equal(shimmer.props.checked, true);
    view.change(texts.en.dockShimmer, false);
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls, [{ dockShimmer: false }]);
  } finally { unmount(); }
});

test("dock choices save only the selected preferences and preserve icon size", async () => {
  const view = fixture("dock", { autoHide: true, iconSize: 64 });
  const unmount = await view.mount();
  try {
    view.change(texts.en.showStart, false);
    view.change(texts.en.pinExplorer, false);
    view.change(texts.en.showTrash, false);
    view.change(texts.en.showDownloads, false);
    view.change(texts.en.dockDensity, "compact");
    view.change(texts.en.dockAutoHideSpeed, "fast");
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls, [{
      showStart: false, pinExplorer: false, showTrash: false, showDownloads: false,
      dockDensity: "compact", dockAutoHideSpeed: "fast"
    }]);
    const controls = [...elements(view.body())];
    const startChoice = controls.find((node) =>
      node.props.label === texts.en.startIcon && "options" in node.props);
    assert.equal(startChoice.props.value, "logo");
    const logoOption = startChoice.props.options.find((option) => option.value === "logo");
    const previewTree = logoOption.preview.type(logoOption.preview.props);
    assert.deepEqual([...elements(previewTree)].map((node) => node.props.item).filter(Boolean), ["start-logo"],
      "the preview shows only the icon being chosen");
    for (const label of [texts.en.showStart, texts.en.pinExplorer, texts.en.showTrash, texts.en.showDownloads]) {
      assert.equal(controls.find((node) => node.props.label === label && "checked" in node.props).props.checked, false);
    }
    assert.equal(controls.find((node) => node.props.label === texts.en.size && "value" in node.props).props.value, 64);
    const html = renderToStaticMarkup(view.body());
    assert.ok(html.includes('checked="" value="compact"'));
    assert.ok(html.includes('checked="" value="fast"'));
  } finally { unmount(); }
});

test("returning to Settings reflects dock removals without overwriting local edits", async () => {
  let finishSave;
  const view = fixture("dock", {}, () => new Promise((resolve) => { finishSave = resolve; }));
  const unmount = await view.mount();
  const checked = (label) => [...elements(view.body())]
    .find((node) => node.props.label === label && "checked" in node.props).props.checked;
  try {
    view.external({ showDownloads: false });
    assert.equal(checked(texts.en.showDownloads), true);
    await view.focus();
    assert.equal(checked(texts.en.showDownloads), false);
    view.change(texts.en.showDownloads, true);
    await view.focus(); // Flushes the unsaved change before requesting another snapshot.
    view.change(texts.en.showTrash, false);
    finishSave();
    await settle();
    assert.equal(checked(texts.en.showDownloads), true);
    assert.equal(checked(texts.en.showTrash), false);
    assert.deepEqual(view.calls, [{ showDownloads: true }]);
  } finally { unmount(); }
});

test("the theme picker offers every theme with a preview, saves only the choice and themes Settings", async () => {
  const themes = ["auto", "light", "dark", "frosted", "clear", "liquidGlass"];
  for (const language of Object.keys(texts)) {
    const view = fixture("appearance", { language });
    const picker = [...elements(view.body())].find((node) => node.props.label === texts[language].theme);
    assert.equal(picker.props.columns, 3);
    assert.deepEqual(picker.props.options.map((option) => option.value), themes);
    assert.ok(picker.props.options.every((option) => option.preview && option.label));
    assert.equal(picker.props.value, "auto");
  }
  const view = fixture("appearance");
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.themes, [null], "automatic follows Windows");
    view.change(texts.en.theme, "frosted");
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls, [{ appearance: "frosted" }]);
    // An old file without the setting reads as automatic.
    const old = fixture("appearance", { appearance: undefined });
    const picker = [...elements(old.body())].find((node) => node.props.label === texts.en.theme);
    assert.equal(picker.props.value, "auto");
  } finally { unmount(); }
});

test("material presets follow the Windows app theme instead of forcing Settings light or dark", async () => {
  for (const appearance of ["auto", "frosted", "clear", "liquidGlass", "light", "dark"]) {
    const view = fixture("appearance", { appearance });
    const unmount = await view.mount();
    try {
      assert.deepEqual(view.themes, [appearance === "light" || appearance === "dark" ? appearance : null], appearance);
      assert.deepEqual(view.calls, [], "following Windows must not rewrite user preferences");
    } finally { unmount(); }
  }
});

test("the frosted preview explains its adaptive palette without adding another preference", () => {
  const view = fixture("appearance", { appearance: "frosted" });
  const picker = [...elements(view.body())].find((node) => node.props.label === texts.en.theme);
  const frosted = picker.props.options.find((option) => option.value === "frosted");
  assert.equal(frosted.detail, texts.en.themeAutoDetail);
  const html = renderToStaticMarkup(frosted.preview);
  assert.equal((html.match(/data-theme="frosted"/g) ?? []).length, 2);
  assert.match(html, /data-dark=""/);
  assert.match(html, /data-half=""/);
});

test("Liquid Glass replaces Aurora and previews both palettes for the dock and menu bar", async () => {
  const view = fixture("appearance");
  const picker = [...elements(view.body())].find((node) => node.props.label === texts.en.theme);
  assert.ok(!picker.props.options.some((option) => option.value === "aurora"));
  const liquid = picker.props.options.find((option) => option.value === "liquidGlass");
  assert.equal(liquid.detail, texts.en.themeAutoDetail);
  const html = renderToStaticMarkup(liquid.preview);
  assert.equal((html.match(/data-theme="liquidGlass"/g) ?? []).length, 2);
  assert.match(html, /data-dark=""/);
  const unmount = await view.mount();
  try {
    view.change(texts.en.theme, "liquidGlass");
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls, [{ appearance: "liquidGlass" }]);
    assert.ok(view.themes.every((theme) => theme === null));
  } finally { unmount(); }
});

test("the menu bar shares the dock theme until given its own, which saves on its own key", async () => {
  for (const language of Object.keys(texts)) {
    const view = fixture("appearance", { language, appearance: "liquidGlass", menuBarAppearance: undefined });
    const nodes = [...elements(view.body())];
    const same = nodes.find((node) => node.props.label === texts[language].menuBarThemeSame && "checked" in node.props);
    assert.equal(same.props.checked, true);
    const second = nodes.find((node) => node.props.label === texts[language].menuBarTheme && node.props.options);
    assert.equal(second.props.value, "liquidGlass", "the closed picker shows the dock's theme");
    const row = nodes.find((node) => node.props.label === texts[language].menuBarTheme && "open" in node.props);
    assert.equal(row.props.open, false);
  }

  const view = fixture("appearance", { appearance: "liquidGlass", menuBarAppearance: null });
  const unmount = await view.mount();
  try {
    view.change(texts.en.menuBarThemeSame, false);
    view.fire(32);
    await settle();
    // Starts from the dock's theme: nothing changes until another is picked.
    assert.deepEqual(view.calls, [{ menuBarAppearance: "liquidGlass" }]);
    const nodes = [...elements(view.body())];
    assert.ok(nodes.find((node) => node.props.label === texts.en.themeDock && node.props.options));
    assert.equal(nodes.find((node) => node.props.label === texts.en.menuBarTheme && "open" in node.props).props.open, true);
    view.change(texts.en.menuBarTheme, "dark");
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls.at(-1), { menuBarAppearance: "dark" });
    // The dock's picker still saves only the dock's theme.
    view.change(texts.en.themeDock, "light");
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls.at(-1), { appearance: "light" });
    view.change(texts.en.menuBarThemeSame, true);
    view.fire(32);
    await settle();
    assert.deepEqual(view.calls.at(-1), { menuBarAppearance: null });
  } finally { unmount(); }
});

test("the alert bounce and the preview close button are always on, with no switch left", () => {
  for (const section of ["dock", "windows"]) for (const old of [false, true]) {
    const html = renderToStaticMarkup(fixture(section, { notificationBounce: old, showPreviewCloseButton: old }).body());
    assert.doesNotMatch(html, /Bounce icon on alert|close button on previews/i);
  }
});


test("all translations have complete keys, wallpaper names and intact placeholders", () => {
  const placeholders = (text) => [...text.matchAll(/\{[^}]+\}/g)].map(([match]) => match).sort();
  for (const [language, catalog] of Object.entries(texts)) {
    assert.deepEqual(Object.keys(catalog).sort(), Object.keys(texts.en).sort(), language);
    for (const [key, original] of Object.entries(texts.en)) {
      const values = Array.isArray(original) ? catalog[key] : [catalog[key]];
      const originals = Array.isArray(original) ? original : [original];
      assert.equal(values.length, originals.length, `${language}/${key}`);
      values.forEach((value, index) => {
        assert.equal(typeof value, "string");
        assert.ok(value.trim(), `${language}/${key}`);
        assert.deepEqual(placeholders(value), placeholders(originals[index]), `${language}/${key}`);
      });
    }
  }
});

test("language uses one dropdown and changing it preserves other preferences", async () => {
  for (const language of Object.keys(texts)) {
    const view = fixture("system", { language });
    const control = [...elements(view.body())].find((node) => node.props.label === texts[language].language && typeof node.props.onChange === "function");
    const html = renderToStaticMarkup(control);
    assert.match(html, /<select /);
    assert.doesNotMatch(html, /radiogroup/);
    assert.equal((html.match(/<option /g) ?? []).length, Object.keys(texts).length + 1);
    for (const other of Object.keys(texts)) {
      view.change(texts[language].language, other);
      view.fire(32); await settle();
      assert.deepEqual(view.calls.at(-1), { language: other });
      const root = view.render();
      assert.equal(root.props.lang, other);
      assert.equal(root.props.dir, other === "ar" || other === "fa" ? "rtl" : "ltr");
      const traffic = root.props.children.find((child) => child?.props?.className === "traffic");
      assert.ok(traffic, "window controls stay outside the RTL sidebar");
      assert.ok(traffic.props.children.length === 3, "close, minimize and zoom remain available");
      // Return through the current locale's control, not a stale label.
      view.change(texts[other].language, language);
      view.fire(32); await settle();
    }
  }
});

test("search settings save the whole search group and leave the dock's alone", async () => {
  const view = fixture("search");
  const search = () => [...elements(view.body())].find((node) => node.props.search && node.props.onChange);
  search().props.onChange({ maxRows: 6 });
  view.fire(32); await settle();
  assert.deepEqual(view.calls.at(-1), { search: { ...base.search, maxRows: 6 } });
});

test("reset keeps the folders and keywords the user added to search", async () => {
  const added = { ...base.search, width: 900, folders: ["D:\\Work"], excludedFolders: ["D:\\Old"], keywords: [] };
  const view = fixture("system", { search: added });
  view.button(texts.en.resetButton);
  view.button(texts.en.resetConfirm);
  await settle(); view.fire(32); await settle();
  const saved = view.calls.at(-1).search;
  assert.equal(saved.width, base.search.width);
  assert.deepEqual(saved.folders, added.folders);
  assert.deepEqual(saved.excludedFolders, added.excludedFolders);
  assert.deepEqual(saved.keywords, []);
});

test("Settings opens at the search page only when asked to", async () => {
  for (const [wanted, title] of [["search", "search"], ["elsewhere", "dock"], [null, "dock"]]) {
    const view = fixture("dock", {}, async () => { }, { section: wanted });
    const cleanup = await view.mount();
    assert.equal(view.body().key, title, String(wanted));
    cleanup();
  }
});

test("a recorded shortcut needs Ctrl, Alt or Win and a nameable key", () => {
  const view = fixture("search");
  view.render();
  const { shortcutFrom, keywordFrom } = view.module("SearchSection.tsx");
  const press = (keyCode, ...held) => shortcutFrom({
    keyCode, ctrlKey: held.includes("ctrl"), altKey: held.includes("alt"),
    shiftKey: held.includes("shift"), metaKey: held.includes("win"),
  });
  assert.equal(press(32, "alt"), "Alt+Space");
  assert.equal(press(75, "shift", "ctrl"), "Ctrl+Shift+K");
  assert.equal(press(123, "win"), "Win+F12");
  assert.equal(press(18, "alt"), undefined);
  assert.equal(press(65, "shift"), null);
  assert.equal(press(188, "ctrl"), null);
  assert.equal(press(115, "alt"), null);
  assert.deepEqual(keywordFrom(" YT ", "https://a.com/{query}"), { word: "yt", url: "https://a.com/{query}" });
  assert.equal(keywordFrom("run", "C:\\x.exe {query}"), null);
  assert.equal(keywordFrom("in:", "https://a.com/{query}"), null);
});

test("native WebView2 accelerator events record Alt+Space, reject invalid keys, and swallow trailing Space release", async () => {
  const suspends = [];
  const view = fixture("searchSection", { search: { ...base.search, hotkey: "Ctrl+K" } }, undefined, { suspends });
  const cleanup = await view.mount();
  const shortcutButton = () => [...elements(view.render())].find(
    (node) => node.type === "button" && typeof node.props["aria-label"] === "string" && node.props["aria-label"].startsWith(`${texts.en.searchShortcut}:`),
  );
  try {
    // Native accelerator events are ignored when not recording.
    await view.emitNative("search-shortcut-recorded", { kind: "shortcut", shortcut: "Alt+Space" });
    assert.deepEqual(view.calls, []);

    // Start recording and test rejected, then Alt+Space capture.
    shortcutButton().props.onClick();
    await settle();
    assert.deepEqual(suspends, [true]);

    await view.emitNative("search-shortcut-recorded", { kind: "rejected" });
    assert.deepEqual(view.calls, []);

    await view.emitNative("search-shortcut-recorded", { kind: "shortcut", shortcut: "Alt+Space" });
    assert.deepEqual(view.calls, [{ hotkey: "Alt+Space" }]);
    assert.deepEqual(suspends, [true, false]);

    // Releasing Alt before Space must still swallow the Space keyup so the button does not re-record.
    let altPrevented = false;
    let spacePrevented = false;
    shortcutButton().props.onKeyUp({ key: "Alt", preventDefault() { altPrevented = true; } });
    shortcutButton().props.onKeyUp({ key: " ", preventDefault() { spacePrevented = true; } });
    assert.equal(altPrevented, true);
    assert.equal(spacePrevented, true);

    // Pressing Escape via native accelerator cancels recording without saving.
    shortcutButton().props.onClick();
    await settle();
    await view.emitNative("search-shortcut-recorded", { kind: "cancel" });
    assert.deepEqual(view.calls, [{ hotkey: "Alt+Space" }]);
    assert.deepEqual(suspends, [true, false, true, false]);
  } finally { cleanup(); }
});

test("weather navigation reaches its controls in new and already open Settings without enabling a disabled preference", async () => {
  for (const initial of [false, true]) {
    const view = fixture("appearance", { weather: false }, undefined, { settingsTarget: initial ? "weather" : null });
    const unmount = await view.mount();
    try {
      if (!initial) await view.weatherTarget();
      const html = renderToStaticMarkup(view.body());
      assert.ok(html.includes('id="weather-settings"'));
      assert.ok(html.includes(texts.en.weatherShow));
      assert.deepEqual(view.calls, []);
    } finally { unmount(); }
  }
});

test("weather temperature dropdown saves only the unit without location or network calls", async () => {
  for (const language of Object.keys(texts)) {
    const view = fixture("weather", { language, weather: true, weatherLocationMode: "city" });
    const unmount = await view.mount();
    try {
      const picker = [...elements(view.body())].find((node) => node.props.label === texts[language].weatherTemperatureUnit && "options" in node.props);
      assert.equal(picker.props.value, "celsius");
      assert.deepEqual(picker.props.options.map((o) => o.value), ["celsius", "fahrenheit"]);
      assert.match(renderToStaticMarkup(picker), /<select /);
      view.change(texts[language].weatherTemperatureUnit, "fahrenheit");
      assert.deepEqual(view.calls, [{ weatherTemperatureUnit: "fahrenheit" }]);
      assert.equal([...elements(view.body())].find((node) => node.props.label === texts[language].weatherTemperatureUnit && "options" in node.props).props.value, "fahrenheit");
      assert.deepEqual(view.weatherCalls, []);
      assert.equal(view.timers.size, 0);
    } finally { unmount(); }
  }
});

test("enabled-by-default weather obtains its first automatic fix once without timers", async () => {
  const fix = { latitudeE2: -1363, longitudeE2: -7288, updatedAt: Math.floor(Date.now() / 1000) };
  const city = { label: "Abancay", latitudeE2: fix.latitudeE2, longitudeE2: fix.longitudeE2 };
  const view = fixture("weather", { weather: true }, undefined, { locateWeather: async () => ({ ...fix, city }) });
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.weatherCalls, ["locate"]);
    assert.deepEqual(view.calls, [{ weatherLocation: fix, weatherAutoCity: city }]);
    assert.equal(view.timers.size, 0);
  } finally { unmount(); }
});

test("weather waits for a foreground window before requesting its first location", async () => {
  const previousDocument = globalThis.document;
  let focused = false;
  globalThis.document = { hasFocus: () => focused };
  const fix = { latitudeE2: -1363, longitudeE2: -7288, updatedAt: Math.floor(Date.now() / 1000) };
  const view = fixture("weather", { weather: true }, undefined, { locateWeather: async () => fix });
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.weatherCalls, []);
    focused = true;
    await view.focus();
    await view.focus();
    assert.deepEqual(view.weatherCalls, ["locate"]);
    assert.deepEqual(view.calls, [{ weatherLocation: fix, weatherAutoCity: null }]);
    assert.equal(view.timers.size, 0);
  } finally {
    unmount();
    if (previousDocument === undefined) delete globalThis.document;
    else globalThis.document = previousDocument;
  }
});

test("a location read blocked by initial focus retries on focus but never repeats denied consent", async () => {
  let attempts = 0;
  const view = fixture("weather", { weather: true }, undefined, { locateWeather: async () => { throw ++attempts === 1 ? "focus" : "denied"; } });
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.weatherCalls, ["locate"]);
    await view.focus();
    assert.deepEqual(view.weatherCalls, ["locate", "locate"]);
    await view.focus();
    assert.equal(attempts, 2);
    assert.equal(view.timers.size, 0);
    assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.weatherDenied));
  } finally { unmount(); }
});

test("disabled weather ignores a late location after disabling", async () => {
  let resolve;
  const view = fixture("weather", {}, undefined, { locateWeather: () => new Promise((done) => { resolve = done; }) });
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.weatherCalls, []);
    assert.equal(view.timers.size, 0);
    view.change(texts.en.weatherShow, true);
    assert.deepEqual(view.weatherCalls, ["locate"]);
    view.change(texts.en.weatherShow, false);
    resolve({ latitudeE2: 3872, longitudeE2: -914, updatedAt: 123 });
    await settle();
    assert.deepEqual(view.calls, [{ weather: true }, { weather: false, weatherLocation: null, weatherAutoCity: null }]);
    assert.deepEqual(view.weatherCalls, ["locate", "cancel"]);
  } finally { unmount(); }
});

test("quick weather off/on serializes location prompts and keeps only the latest fix", async () => {
  const resolvers = [];
  const view = fixture("weather", {}, undefined, { locateWeather: () => new Promise((done) => resolvers.push(done)) });
  const unmount = await view.mount();
  try {
    view.change(texts.en.weatherShow, true);
    view.change(texts.en.weatherShow, false);
    view.change(texts.en.weatherShow, true);
    assert.equal(resolvers.length, 1);
    resolvers[0]({ latitudeE2: 100, longitudeE2: 100, updatedAt: 123 });
    await settle();
    assert.equal(resolvers.length, 2);
    const latest = { latitudeE2: 3872, longitudeE2: -914, updatedAt: Math.floor(Date.now() / 1000) };
    resolvers[1](latest);
    await settle();
    assert.deepEqual(view.calls.at(-1), { weatherLocation: latest, weatherAutoCity: null });
    assert.ok(!view.calls.some((patch) => patch.weatherLocation?.latitudeE2 === 100));
  } finally { unmount(); }
});

test("weather permission denial has recovery controls and never invents a location", async () => {
  const view = fixture("weather", {}, undefined, { locateWeather: async () => { throw "denied"; } });
  const unmount = await view.mount();
  try {
    view.change(texts.en.weatherShow, true);
    await settle();
    assert.deepEqual(view.calls.at(-1), { weatherLocation: null, weatherAutoCity: null });
    const html = renderToStaticMarkup(view.body());
    assert.ok(html.includes(texts.en.weatherDenied));
    view.button(texts.en.weatherLocationPrivacy);
    await settle();
    assert.deepEqual(view.weatherCalls, ["locate", "privacy"]);
    assert.equal(view.timers.size, 0);
  } finally { unmount(); }
});

test("fresh weather locations are reused and old fixes refresh only while Settings is open", async () => {
  const now = Math.floor(Date.now() / 1000);
  for (const age of [0, 7 * 3600]) {
    const location = { latitudeE2: 3872, longitudeE2: -914, updatedAt: now - age };
    const view = fixture("weather", {
      weather: true, weatherLocation: location,
      weatherAutoCity: { label: "Lisboa", latitudeE2: 3872, longitudeE2: -914 }
    }, undefined,
      { locateWeather: async () => ({ ...location, updatedAt: now }) });
    const unmount = await view.mount();
    try {
      assert.deepEqual(view.weatherCalls, age ? ["locate"] : []);
      assert.equal(view.timers.size, 0);
    } finally { unmount(); }
  }
});


test("manual weather searches only on submit, saves a city and reuses the automatic fix", async () => {
  const city = { label: "Lima, Perú", latitudeE2: -1205, longitudeE2: -7704 };
  const fix = { latitudeE2: 3872, longitudeE2: -914, updatedAt: Math.floor(Date.now() / 1000) };
  let finish;
  const view = fixture("weather", { weather: true, weatherLocationMode: "city", weatherLocation: fix }, undefined,
    { searchCities: () => new Promise((done) => { finish = done; }) });
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.weatherCalls, []);
    view.input(texts.en.weatherCity, "Lima");
    assert.deepEqual(view.weatherCalls, [], "typing must never perform HTTP");
    view.submit(); view.submit();
    assert.deepEqual(view.weatherCalls, [{ search: "Lima", language: "en" }]);
    finish([city]); await settle();
    view.button(city.label);
    assert.deepEqual(view.calls.at(-1), { weatherCity: city });
    view.change(texts.en.weatherLocation, "auto");
    assert.deepEqual(view.calls.at(-1), { weatherLocationMode: "auto" });
    assert.equal(view.weatherCalls.length, 1, "fresh automatic fix needs no new permission request");
    assert.equal(view.timers.size, 0);
  } finally { unmount(); }
});

test("changing weather mode ignores late Windows fixes and city search responses", async () => {
  let locate, search;
  const view = fixture("weather", {}, undefined, {
    locateWeather: () => new Promise((done) => { locate = done; }),
    searchCities: () => new Promise((done) => { search = done; }),
  });
  const unmount = await view.mount();
  try {
    view.change(texts.en.weatherShow, true);
    view.change(texts.en.weatherLocation, "city");
    locate({ latitudeE2: 100, longitudeE2: 100, updatedAt: 123 });
    await settle();
    assert.ok(!view.calls.some((patch) => patch.weatherLocation));
    view.input(texts.en.weatherCity, "Paris"); view.submit();
    view.change(texts.en.weatherShow, false);
    search([{ label: "Paris, France", latitudeE2: 4886, longitudeE2: 235 }]);
    await settle();
    assert.ok(!renderToStaticMarkup(view.body()).includes("Paris, France"));
    assert.ok(!view.calls.some((patch) => patch.weatherCity));
    assert.equal(view.timers.size, 0);
  } finally { unmount(); }
});

test("city search shows empty results, ignores edited queries and stays off on mount", async () => {
  let resolve;
  const view = fixture("weather", { weather: true, weatherLocationMode: "city" }, undefined,
    { searchCities: () => new Promise((done) => { resolve = done; }) });
  const unmount = await view.mount();
  try {
    view.input(texts.en.weatherCity, "A"); view.submit();
    assert.deepEqual(view.weatherCalls, []);
    view.input(texts.en.weatherCity, "Paris"); view.submit();
    view.input(texts.en.weatherCity, "Lima");
    resolve([{ label: "Paris, France", latitudeE2: 4886, longitudeE2: 235 }]); await settle();
    assert.ok(!renderToStaticMarkup(view.body()).includes("Paris, France"));
    view.submit(); resolve([]); await settle();
    assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.weatherNoCities));
  } finally { unmount(); }
});


test("city search can retry after a network failure without changing the saved city", async () => {
  const saved = { label: "Lima, Perú", latitudeE2: -1205, longitudeE2: -7704 };
  let attempts = 0;
  const view = fixture("weather", { weather: true, weatherLocationMode: "city", weatherCity: saved }, undefined,
    { searchCities: async () => { if (++attempts === 1) throw "unavailable"; return []; } });
  const unmount = await view.mount();
  try {
    view.input(texts.en.weatherCity, "Paris"); view.submit(); await settle();
    assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.weatherSearchError));
    view.submit(); await settle();
    assert.equal(attempts, 2);
    assert.ok(renderToStaticMarkup(view.body()).includes(texts.en.weatherNoCities));
    assert.deepEqual(view.calls, []);
  } finally { unmount(); }
});


test("automatic weather saves and displays the resolved city without the removed helper/footer", async () => {
  const city = { label: "Lima", latitudeE2: -1205, longitudeE2: -7704 };
  const fix = { latitudeE2: city.latitudeE2, longitudeE2: city.longitudeE2, updatedAt: Math.floor(Date.now() / 1000) };
  const view = fixture("weather", {}, undefined, { locateWeather: async () => ({ ...fix, city }) });
  const unmount = await view.mount();
  try {
    view.change(texts.en.weatherShow, true); await settle();
    assert.deepEqual(view.calls.at(-1), { weatherLocation: fix, weatherAutoCity: city });
    const html = renderToStaticMarkup(view.body());
    assert.ok(html.includes("Lima"));
    assert.ok(!html.includes(texts.en.weatherLocationSaved));
    assert.ok(!html.includes(texts.en.weatherAttribution));
    assert.equal(view.timers.size, 0);
  } finally { unmount(); }
});

test("old automatic fixes without city names are resolved once and failures keep valid weather", async () => {
  const fix = { latitudeE2: 3872, longitudeE2: -914, updatedAt: Math.floor(Date.now() / 1000) };
  const view = fixture("weather", { weather: true, weatherLocation: fix }, undefined,
    { locateWeather: async () => ({ ...fix, city: null }) });
  const unmount = await view.mount();
  try {
    assert.deepEqual(view.weatherCalls, ["locate"]);
    assert.deepEqual(view.calls.at(-1), { weatherLocation: fix, weatherAutoCity: null });
    view.render();
    assert.equal(view.weatherCalls.length, 1);
    assert.equal(view.timers.size, 0);
  } finally { unmount(); }
});


test("display app scope is a Dock dropdown independent of mirror and workspace preferences", async () => {
  const view = fixture("dock", { dockApps: undefined, dockAllDisplays: true, showOtherWorkspaces: true });
  const cleanup = await view.mount();
  const selector = () => [...elements(view.body())].find((node) => node.props.label === texts.en.dockApps && "options" in node.props);
  try {
    assert.equal(selector().props.value, "all");
    assert.deepEqual(selector().props.options.map((option) => option.value), ["all", "display"]);
    const placement = [...elements(view.body())].find((node) => node.props.label === texts.en.dockMonitor && node.props.options);
    assert.equal(placement.props.options.find((option) => option.value === placement.props.value).label, texts.en.dockMonitorAll);
    for (const choice of ["display", "all"]) {
      view.change(texts.en.dockApps, choice);
      view.fire(32);
      await settle();
      assert.equal(selector().props.value, choice);
      assert.deepEqual(view.calls.at(-1), { dockApps: choice });
    }
    for (const section of ["appearance", "windows", "menubar", "island", "system"]) {
      assert.ok(![...elements(fixture(section).body())].some((node) => node.props.label === texts.en.dockApps));
    }
  } finally { cleanup(); }
});


test("one placement dropdown replaces the mirror toggle and saves compatible choices atomically", async () => {
  const displays = [
    { id: "monitor-a", name: "Primary", width: 1920, height: 1080, primary: true },
    { id: "monitor-b", name: "External", width: 2560, height: 1440, primary: false },
  ];
  for (const language of Object.keys(texts)) {
    const t = texts[language];
    const view = fixture("dock", {
      language, dockMonitor: "monitor-b", dockAllDisplays: true,
      dockApps: "display", showOtherWorkspaces: true, menuBarAllDisplays: false
    }, undefined, { displays });
    const cleanup = await view.mount();
    const placement = () => [...elements(view.body())].filter((node) => node.props.label === t.dockMonitor && node.props.onChange);
    try {
      assert.equal(placement().length, 1);
      assert.ok(!("checked" in placement()[0].props), "one selector, no competing toggle");
      const all = placement()[0].props.options.find((option) => option.label === t.dockMonitorAll).value;
      assert.equal(placement()[0].props.value, all);
      assert.equal(view.calls.length, 0, "existing settings are never normalized on mount");
      view.change(t.dockMonitor, "monitor-a");
      view.fire(32); await settle();
      assert.deepEqual(view.calls.at(-1), { dockAllDisplays: false, dockMonitor: "monitor-a" });
      view.change(t.dockMonitor, all);
      view.fire(32); await settle();
      assert.deepEqual(view.calls.at(-1), { dockAllDisplays: true }, "all displays preserves the remembered monitor");
      assert.equal(placement()[0].props.value, all);
      view.change(t.dockMonitor, "");
      view.fire(32); await settle();
      assert.deepEqual(view.calls.at(-1), { dockAllDisplays: false, dockMonitor: null });
      const selectors = [...elements(view.body())].filter((node) => node.props.options);
      const locationIndex = selectors.findIndex((node) => node.props.label === t.dockMonitor);
      assert.equal(selectors[locationIndex + 1].props.label, t.dockApps, "related choices stay adjacent");
      assert.equal(selectors[locationIndex + 1].props.value, "display");
      assert.ok(view.calls.every((change) => Object.keys(change).every((key) => ["dockMonitor", "dockAllDisplays"].includes(key))));
    } finally { cleanup(); }
  }
});

test("per-display dock position overrides show only with all displays and save cleanly", async () => {
  const t = texts.en;
  const displays = [
    { id: "display-1", name: "Dell", width: 2560, height: 1440, primary: true },
    { id: "display-2", name: "LG", width: 1920, height: 1080, primary: false },
    { id: "display-3", name: "Laptop", width: 1920, height: 1200, primary: false },
  ];
  const rowOpen = (view) => Boolean([...elements(view.body())].find(
    (node) => node.props.label === t.dockPositionByDisplay && "open" in node.props,
  )?.props.open);

  // Hidden when all-displays is off or only a single display is connected.
  assert.equal(rowOpen(fixture("dock", { dockAllDisplays: false }, undefined, { displays })), false);
  assert.equal(rowOpen(fixture("dock", { dockAllDisplays: true }, undefined, { displays: [displays[0]] })), false);

  const view = fixture("dock", {
    dockPosition: "bottom",
    dockAllDisplays: true,
    dockPositionByDisplay: { "DISPLAY-1": "right", "disconnected-4": "left" },
  }, undefined, { displays });
  const unmount = await view.mount();
  try {
    assert.equal(rowOpen(view), true);
    const label1 = `${t.dockPositionByDisplay}: 1 · Dell`;
    const label2 = `${t.dockPositionByDisplay}: 2 · LG`;
    const control = (label) => [...elements(view.body())].find(
      (node) => node.props.label === label && typeof node.props.onChange === "function",
    );
    assert.equal(control(label1).props.value, "right");
    assert.equal(control(label2).props.value, "default");

    view.change(label2, "left");
    view.fire(32); await settle();
    assert.deepEqual(view.calls.at(-1), {
      dockPositionByDisplay: { "DISPLAY-1": "right", "disconnected-4": "left", "display-2": "left" },
    });

    view.change(label1, "default");
    view.fire(32); await settle();
    assert.deepEqual(view.calls.at(-1), {
      dockPositionByDisplay: { "disconnected-4": "left", "display-2": "left" },
    });
  } finally { unmount(); }
});

test("the app display filter hides for one screen unless a saved local choice needs to stay editable", async () => {
  const one = [{ id: "a", name: "Panel", width: 1920, height: 1080, primary: true }];
  for (const [displays, dockApps, visible] of [[one, undefined, false], [one, "all", false], [one, "display", true],
  [[...one, { ...one[0], id: "b" }], "all", true], [[], "all", true]]) {
    const view = fixture("dock", { dockApps }, undefined, { displays });
    const cleanup = await view.mount();
    try {
      const selector = [...elements(view.body())].find((node) => node.props.label === texts.en.dockApps && node.props.onChange);
      assert.equal(Boolean(selector), visible);
      if (dockApps === "display") assert.equal(selector.props.value, "display");
      assert.deepEqual(view.calls, []);
      assert.equal(view.timers.size, 0, "no monitor polling introduced");
    } finally { cleanup(); }
  }
});

test("distance from windows shows only in always-visible mode and stays complementary to animation speed", async () => {
  for (const [autoHide, smartHide, showsGap] of [
    [false, false, true],
    [true, false, false],
    [false, true, false],
    [true, true, false],
  ]) {
    const view = fixture("dock", { autoHide, smartHide, dockWindowGap: 4 });
    const cleanup = await view.mount();
    const subRow = (label) => [...elements(view.body())].find((node) => node.props.label === label && "open" in node.props);
    try {
      assert.equal(subRow(texts.en.dockWindowGap).props.open, showsGap);
      assert.equal(subRow(texts.en.dockAutoHideSpeed).props.open, !showsGap);
      if (!showsGap) {
        view.change(texts.en.dockHidingMode, "visible");
        view.fire(32); await settle();
        assert.equal(subRow(texts.en.dockWindowGap).props.open, true);
        assert.equal(subRow(texts.en.dockAutoHideSpeed).props.open, false);
        assert.deepEqual(view.calls, [{ autoHide: false, smartHide: false }], "switching modes preserves dockWindowGap");
      }
    } finally { cleanup(); }
  }
});

test("sliders render the tactile pill track, ticks, vertical handle, and safe edge ratios", async () => {
  // Minimum, middle, maximum, and degenerate (min === max) slider states.
  const view = fixture("dock", { dockEdgeGap: 0, iconSize: 112, magnification: true, magnifiedSize: 112, dockWindowGap: 32 });
  const cleanup = await view.mount();
  try {
    const html = renderToStaticMarkup(view.body());
    assert.ok(html.includes('class="slider-track"'));
    assert.ok(html.includes('class="slider-fill"'));
    assert.ok(html.includes('class="slider-ticks"'));
    assert.ok(html.includes('class="slider-handle"'));
    assert.ok(html.includes('data-edge="min"'), "minimum value marks min edge cleanly");
    assert.ok(html.includes('data-edge="max"'), "maximum value marks max edge cleanly");
    assert.ok(!html.includes("NaN"), "equal min and max must never emit NaN ratios");
  } finally { cleanup(); }

  // Unitless sliders (like maxRows) omit trailing spaces in aria-valuetext and readout.
  const searchView = fixture("search", { search: { ...base.search, maxRows: 8 } });
  const cleanupSearch = await searchView.mount();
  try {
    const html = renderToStaticMarkup(searchView.body());
    assert.ok(html.includes('aria-valuetext="8"'));
    assert.ok(html.includes('<output class="slider-value" aria-hidden="true">8</output>'));
  } finally { cleanupSearch(); }
});

test("enclosed tile icon scale shows for all squircle styles across every density and resets cleanly", async () => {
  for (const [iconTiles, iconTileStyle, dockDensity, expectedOpen] of [
    [false, "light", "compact", false],
    [false, "light", "normal", false],
    [false, "light", "spacious", false],
    [true, "light", "compact", true],
    [true, "dark", "compact", true],
    [true, "tinted", "compact", true],
    [true, "light", "normal", true],
    [true, "dark", "normal", true],
    [true, "tinted", "spacious", true],
  ]) {
    const view = fixture("dock", { iconTiles, iconTileStyle, dockDensity, iconTileScale: 100 });
    const cleanup = await view.mount();
    const scaleRow = () => [...elements(view.body())].find((node) => node.props.label === texts.en.iconTileScale && "open" in node.props);
    try {
      assert.equal(scaleRow().props.open, expectedOpen, `${iconTiles}/${iconTileStyle}/${dockDensity}`);
    } finally { cleanup(); }
  }

  const view = fixture("dock", { iconTiles: true, iconTileStyle: "light", dockDensity: "compact", iconTileScale: 100 });
  const cleanup = await view.mount();
  const scaleRow = () => [...elements(view.body())].find((node) => node.props.label === texts.en.iconTileScale && "open" in node.props);
  const resetButton = () => [...elements(view.body())].find((node) => node.type === "button" && node.props.children === texts.en.iconTileScaleReset);
  try {
    assert.equal(resetButton().props.disabled, true);
    view.change(texts.en.iconTileScale, 115);
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ iconTileScale: 115 }]);
    assert.equal(resetButton().props.disabled, false);

    // Switching to Original hides the control without clearing the saved scale.
    view.change(texts.en.iconStyle, "original");
    view.fire(32); await settle();
    assert.equal(scaleRow().props.open, false);
    assert.deepEqual(view.calls.at(-1), { iconTiles: false });

    // Returning to a squircle style shows the saved 115% and lets Reset restore 100%.
    view.change(texts.en.iconStyle, "dark");
    view.fire(32); await settle();
    assert.equal(scaleRow().props.open, true);
    assert.equal(resetButton().props.disabled, false);
    resetButton().props.onClick();
    view.fire(32); await settle();
    assert.deepEqual(view.calls.at(-1), { iconTileScale: 100 });
    assert.equal(resetButton().props.disabled, true);
  } finally { cleanup(); }
});

test("segmented radios and outer window clip prevent focus-scrolling the sidebar out of view", () => {
  const css = readFileSync(path.join(source, "styles.css"), "utf8");
  assert.match(css, /html,\s*body,\s*#root\s*\{[^}]*overflow:\s*clip;/s);
  assert.match(css, /\.window\s*\{[^}]*overflow:\s*clip;/s);
  assert.match(css, /\.content\s*\{[^}]*overflow:\s*clip;/s);
  assert.match(css, /\.content-body\s*\{[^}]*position:\s*relative;/s);
  assert.match(css, /\.segment\s*\{[^}]*position:\s*relative;/s);
  assert.match(css, /\.sr-only,\s*\.visual-choice input\s*\{[^}]*top:\s*0;[^}]*inset-inline-start:\s*0;/s);
});

test("dock usage card is off by default and does not touch the menu bar's own usage", async () => {
  const view = fixture("dock", { menuBar: false, aiUsage: false });
  const cleanup = await view.mount();
  try {
    view.change(texts.en.dockUsage, true);
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ dockUsage: true }]);
    const notices = [...elements(view.body())].find((node) => node.props.label === texts.en.menuBarIslandAiNotices && "open" in node.props);
    assert.equal(notices.props.open, true);
  } finally { cleanup(); }
});

test("dock media card toggle works independently of the menu bar and exposes player controls", async () => {
  const view = fixture("dock", { menuBar: false, dockMusic: false });
  const cleanup = await view.mount();
  const subRow = (label) =>
    [...elements(view.body())].find((node) => node.props.label === label && "open" in node.props);
  try {
    assert.equal(subRow(texts.en.menuBarPlayerStyle).props.open, false);
    assert.equal(subRow(texts.en.menuBarLocalMusic).props.open, false);
    view.change(texts.en.dockMusic, true);
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ dockMusic: true }]);
    assert.equal(subRow(texts.en.menuBarPlayerStyle).props.open, true);
    assert.equal(subRow(texts.en.menuBarIslandDarkPopups).props.open, true);
    assert.equal(subRow(texts.en.menuBarLocalMusic).props.open, true);
    assert.equal(subRow(texts.en.menuBarMusicFolder).props.open, true);
  } finally { cleanup(); }
});

test("dock status card toggle works independently of the menu bar and exposes notifications option", async () => {
  const view = fixture("dock", { menuBar: false, dockStatus: false });
  const cleanup = await view.mount();
  const subRow = (label) =>
    [...elements(view.body())].find((node) => node.props.label === label && "open" in node.props);
  try {
    assert.equal(subRow(texts.en.menuBarNotifications).props.open, false);
    assert.equal(subRow(texts.en.accessoryBattery).props.open, false);
    view.change(texts.en.dockStatus, true);
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ dockStatus: true }]);
    assert.equal(subRow(texts.en.menuBarNotifications).props.open, true);
    assert.equal(subRow(texts.en.accessoryBattery).props.open, true);
  } finally { cleanup(); }
});

test("dock system monitor card toggle works independently of the menu bar", async () => {
  const view = fixture("dock", { menuBar: false, menuBarSystemMonitor: false, dockSystemMonitor: false });
  const cleanup = await view.mount();
  try {
    view.change(texts.en.dockSystemMonitor, true);
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ dockSystemMonitor: true }]);
  } finally { cleanup(); }
});

test("dock shelf card is off by default and leaves the menu bar's own shelf alone", async () => {
  const view = fixture("dock", { menuBar: false });
  const cleanup = await view.mount();
  try {
    view.change(texts.en.dockShelf, true);
    view.fire(32); await settle();
    assert.deepEqual(view.calls, [{ dockShelf: true }]);
  } finally { cleanup(); }
});

test("the phrases start with samples, keep one per line and are shared by the bar and the Dock", () => {
  for (const language of Object.keys(texts)) {
    const t = texts[language];
    const view = fixture("menubar", { language });
    const { QuotesCard, DockQuoteRows, quotesFrom } = view.module("QuotesCard.tsx");
    const samples = quotesFrom(t.quotesSample);
    assert.equal(samples.length, 3, language);
    for (const [Part, key, label] of [[QuotesCard, "menuBarQuote", t.quotesShow], [DockQuoteRows, "dockQuote", t.dockQuote]]) {
      const part = (config) => {
        const patches = [];
        const props = { t, config, update: (patch) => patches.push(patch) };
        const nodes = [...elements(Part(props))].flatMap((node) =>
          node.type.name === "QuoteOptions" ? [...elements(node.type(node.props))] : [node]);
        return { patches, by: (name, prop) => nodes.find((node) => node.props.label === name && prop in node.props) };
      };
      const off = part({ quotes: [] });
      assert.equal(off.by(t.quotesList, "open").props.open, false);
      off.by(label, "onChange").props.onChange(true);
      assert.deepEqual(off.patches, [{ [key]: true, quotes: samples }]);

      // The user's own are never replaced, and one alone has nothing to change to.
      const own = part({ quotes: ["Mine"] });
      own.by(label, "onChange").props.onChange(true);
      own.by(label, "onChange").props.onChange(false);
      assert.deepEqual(own.patches, [{ [key]: true }, { [key]: false }]);
      assert.equal(part({ [key]: true, quotes: ["Mine"] }).by(t.quotesChange, "open").props.open, false);

      const on = part({ [key]: true, quotes: ["a", "b"] });
      assert.equal(on.by(t.quotesChange, "open").props.open, true);
      on.by(t.quotesChange, "onChange").props.onChange("daily");
      on.by(t.quotesList, "onSave").props.onSave(quotesFrom("  a \n\n" + "x".repeat(99) + "\n1\n2\n3\n4\n5"));
      assert.deepEqual(on.patches, [{ quoteChange: "daily" }, { quotes: ["a", "x".repeat(80), "1", "2", "3", "4"] }]);
    }
  }
});

test("the Dock's phrase shows in the cards preview only when there is one", () => {
  const html = (config) => renderToStaticMarkup(fixture("dock", config).body()).split('class="cards-hint"')[0];
  assert.ok(!html({ dockQuote: true, quotes: [] }).includes("mini-quote"));
  assert.ok(!html({ menuBarQuote: true, quotes: ["Mine"] }).includes("mini-quote"));
  assert.match(html({ dockQuote: true, quotes: ["Mine"] }), /mini-quote[^>]*><span>Mine</);
});

test("every Dock card is drawn beside its switch, even while all are off", () => {
  const html = renderToStaticMarkup(fixture("dock", { weather: false, quotes: [] }).body());
  const rows = html.split('class="dock-card-icon"').slice(1);
  assert.deepEqual(rows.map((row) => row.match(/class="mini-([a-z]+)"/)[1]),
    ["clock", "weather", "media", "usage", "monitor", "shelf", "quote", "status"]);
  assert.ok(html.includes(texts.en.quotesSample.split("\n")[0]), "a sample phrase stands in until there is one");
});
