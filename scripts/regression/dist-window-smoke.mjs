import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, realpathSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { CHUNK_INDEX_FILE, buildInitScript, computeExpectedDefaultSlots, createDistServer, exportGitRefTree, featureOwnedChunksFor, findChunkCycles, loadChunkIndex } from "./distWindowSmokeEnv.mjs";
import { withBrowser } from "./run-regression.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function evalJson(session, expression) {
  const { result, exceptionDetails } = await session.send("Runtime.evaluate", {
    expression: `JSON.stringify(${expression})`,
    awaitPromise: true,
    returnByValue: true,
  });
  if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text ?? "Runtime.evaluate failed");
  return result?.value ? JSON.parse(result.value) : null;
}

async function pollUntil(fn, timeoutMs = 4_000, intervalMs = 60) {
  const deadline = Date.now() + timeoutMs;
  let last = null;
  while (Date.now() < deadline) {
    last = await fn();
    if (last?.ok) return last.value;
    await sleep(intervalMs);
  }
  return last?.value ?? null;
}

export function checkExactRealSlot(failures, label, entries, expectedIds, { allowPlaceholdersFor = new Set() } = {}) {
  const list = entries ?? [];
  const actualIds = list.map((e) => e.id).sort();
  const expSet = new Set(expectedIds);
  const actSet = new Set(actualIds);
  const missing = expectedIds.filter((id) => !actSet.has(id));
  const extra = actualIds.filter((id) => !expSet.has(id));
  if (missing.length > 0 || extra.length > 0) {
    failures.push(`${label}: id mismatch (expected ${expectedIds.length}, got ${actualIds.length}; missing=[${missing.join(",")}], extra=[${extra.join(",")}])`);
  }
  const placeholders = list.filter((e) => e.placeholder && !allowPlaceholdersFor.has(e.id)).map((e) => e.id);
  if (placeholders.length > 0) {
    failures.push(`${label}: ${placeholders.length} item(s) are still lazy placeholders instead of real components: [${placeholders.join(", ")}]`);
  }
}

function checkWindowHealth(failures, label, snap, session) {
  if (!snap?.ready || snap.crashed) failures.push(`${label}: window failed to mount or crashed`);
  if (session.errors.length > 0) failures.push(`${label}: runtime exception: ${session.errors[0]}`);
  if (snap?.boundaryErrors?.length) failures.push(`${label}: slot error: ${snap.boundaryErrors.join("; ")}`);
}

export function checkZeroDisabledFeatureChunks(failures, label, chunkIndex, catalog, disabledIds, onPaths, offPaths, options) {
  if (!chunkIndex) { failures.push(`${label}: missing build chunk index (${CHUNK_INDEX_FILE})`); return; }
  const onSet = onPaths ? new Set(onPaths) : null;
  const offSet = new Set(offPaths);
  for (const pluginId of disabledIds) {
    const plugin = catalog.find((item) => item.id === pluginId);
    if (!plugin) { failures.push(`${label}: unknown built-in plugin id "${pluginId}"`); continue; }
    const owned = featureOwnedChunksFor(chunkIndex, plugin.root, options);
    if (owned.size === 0) { failures.push(`${label}: build chunk index mapped 0 feature chunks for ${pluginId} (features/${plugin.root})`); continue; }
    if (onSet && ![...owned].some((p) => onSet.has(p))) {
      failures.push(`${label}: expected ${pluginId} (features/${plugin.root}) to request >=1 feature chunk when enabled, got 0`);
    }
    const leaked = [...owned].filter((p) => offSet.has(p)).sort();
    if (leaked.length > 0) {
      failures.push(`${label}: expected 0 feature chunk requests for disabled ${pluginId} (features/${plugin.root}), but requested ${leaked.length}: [${leaked.join(", ")}]`);
    }
  }
}

async function openWithSeed(session, url, initOpts) {
  await session.freshPage();
  await session.send("Page.addScriptToEvaluateOnNewDocument", { source: buildInitScript(initOpts) });
  await session.send("Page.navigate", { url });
}

export async function buildProductionDist(rootDir = ROOT, outDir) {
  const viteEntryUrl = pathToFileURL(path.join(ROOT, "node_modules/vite/dist/node/index.js")).href;
  const script = `
    import { writeFileSync } from "node:fs";
    import path from "node:path";
    const { build } = await import(process.argv[3]);
    const res = await build({
      root: process.argv[1],
      configFile: path.join(process.argv[1], "src/desktop/ui/vite.config.ts"),
      logLevel: "error",
      build: { outDir: process.argv[2], emptyOutDir: true },
    });
    const outs = Array.isArray(res) ? res : [res];
    const chunks = {};
    for (const out of outs) {
      for (const item of out?.output ?? []) {
        if (item.type !== "chunk") continue;
        chunks["/" + item.fileName.replace(/\\\\/g, "/")] = {
          imports: (item.imports ?? []).map((f) => "/" + f.replace(/\\\\/g, "/")),
          modules: Object.keys(item.modules ?? {}).map((m) => m.split("?")[0].replace(/\\\\/g, "/")),
        };
      }
    }
    writeFileSync(path.join(process.argv[2], ${JSON.stringify(CHUNK_INDEX_FILE)}), JSON.stringify(chunks));
  `;
  execFileSync(process.execPath, ["--input-type=module", "-e", script, rootDir, outDir, viteEntryUrl], { cwd: rootDir, stdio: "inherit" });
}

const THREE_CARDS_STORAGE = {
  "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" },
  "fuyu-desktop-widgets": {
    enabled: true, monitorKey: null, locked: false, opacity: 88,
    widgets: [{ id: "todos", widgetId: "todos", size: "m", x: 40, y: 40 }, { id: "month-calendar", widgetId: "month-calendar", size: "l", x: 340, y: 40 }, { id: "pomodoro", widgetId: "pomodoro", size: "s", x: 700, y: 40 }],
  },
};

const EXTRA_WINDOWS = [
  { name: "clipboard", query: "?window=clipboard", label: "clipboard-popup" },
  { name: "screenshot", query: "?window=screenshot", label: "screenshot-overlay-0" },
  { name: "translation", query: "?window=translation", label: "translation" },
  { name: "plugin-window", query: "?window=plugin-window&plugin=%40demo%2Fclock&windowId=main", label: "plugin-win-0" },
  { name: "onboarding", query: "?window=onboarding", label: "onboarding" },
];

export async function runDistWindowSmoke({ rootDir = ROOT, distDir, collectMetrics = false, checkDisabledChunks = true, checkExtraWindows = true } = {}) {
  const expected = computeExpectedDefaultSlots(rootDir);
  let tempDir = null;
  let targetDist = distDir;
  if (!targetDist) {
    tempDir = realpathSync(mkdtempSync(path.join(os.tmpdir(), "fuyu-dist-smoke-")));
    targetDist = tempDir;
    await buildProductionDist(rootDir, targetDist);
  } else if (!existsSync(path.join(targetDist, "index.html"))) {
    throw new Error(`No index.html in dist directory: ${targetDist}`);
  }

  const chunkIndex = loadChunkIndex(targetDist);
  const server = createDistServer(targetDist);
  const baseUrl = await server.listen();
  const failures = [];
  const metrics = {};

  if (chunkIndex && checkDisabledChunks) {
    const cycles = findChunkCycles(chunkIndex);
    if (cycles.length > 0) {
      failures.push(`bundle static chunk graph has ${cycles.length} circular import cycle(s): ${cycles.slice(0, 3).map((c) => c.join(" -> ")).join(" | ")}`);
    }
    const devOnlyLeaks = Object.entries(chunkIndex)
      .filter(([, info]) => (info?.modules ?? []).some((m) => /\/src\/desktop\/ui\/features\/plugin-kernel\/(?:ipcLedger|diagnostics)\.ts$/.test(m)))
      .map(([chunk]) => chunk);
    if (devOnlyLeaks.length > 0) {
      failures.push(`production bundle retained DEV-only plugin diagnostics module(s) in [${devOnlyLeaks.join(", ")}]`);
    }
  }

  try {
    await withBrowser(async (session) => {
      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/`, { catalog: expected.catalog, windowLabel: "main", storage: { "fuyu-locale": "zh-CN" } });
      const coldState = await pollUntil(async () => {
        const st = await evalJson(session, "window.__fuyuSmokeState()");
        return { ok: Boolean(st?.firstFrameNotified), value: st };
      }, 10_000);
      if (!coldState?.firstFrameNotified) failures.push("island: notify_island_first_frame was not called");
      if (collectMetrics) metrics.islandColdFirstFrame = server.firstFrameJsMetrics();
      await sleep(150);
      const islandSnap = await evalJson(session, "window.__fuyuInspectSlots()");
      checkWindowHealth(failures, "island", islandSnap, session);
      checkExactRealSlot(failures, "island mounted island.runner/v1", islandSnap?.mountedBySlot?.["island.runner/v1"], expected.islandBySlot["island.runner/v1"] ?? []);
      for (const [slotName, expIds] of Object.entries(expected.islandBySlot)) {
        checkExactRealSlot(failures, `island registered ${slotName}`, islandSnap?.registeredBySlot?.[slotName], expIds);
      }

      if (collectMetrics) {
        const switchCache = Object.fromEntries(expected.catalog.map((p) => [p.id, p.defaultOff !== true]));
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/`, {
          catalog: expected.catalog, windowLabel: "main",
          storage: { "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" }, "fuyu-builtin-switches-cache": switchCache },
        });
        await pollUntil(async () => { const st = await evalJson(session, "window.__fuyuSmokeState()"); return { ok: Boolean(st?.firstFrameNotified), value: st }; }, 10_000);
        metrics.islandWarmFirstFrame = server.firstFrameJsMetrics();
      }

      const sideDockPages = { version: 1, order: ["todo", "calendar", "clipboard", "agents"], hidden: [], placement: { todo: "right", calendar: "right", clipboard: "right", agents: "right" } };
      const expectedSideRunners = ["agent-status.runner", "calendar.runner", "clipboard.runner", "screenshot.runner", "todos.runner"];
      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=side&edge=right`, {
        catalog: expected.catalog, windowLabel: "side-right", agentActive: true,
        storage: {
          "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" },
          "fuyu-side-docks": { version: 1, stages: 3, handleDot: true, right: { enabled: true, along: 0.5, pinned: false, lastPage: "todo" } },
          "fuyu-island-pages": sideDockPages,
        },
      });
      const sideHandleSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(snap?.ready && runners.length === expectedSideRunners.length && runners.every((r) => !r.placeholder) && snap?.handleDotStatus === "running"), value: snap };
      }, 4_000);
      if (collectMetrics) metrics.sideDockHandleFirstScreen = server.jsMetrics();
      checkWindowHealth(failures, "side-dock (handle)", sideHandleSnap, session);
      checkExactRealSlot(failures, "side-dock (handle) mounted island.runner/v1", sideHandleSnap?.mountedBySlot?.["island.runner/v1"], expectedSideRunners);
      if (sideHandleSnap?.handleDotStatus !== "running") failures.push(`side-dock (handle): expected handleDot data-status="running" from agent-status.runner, got ${JSON.stringify(sideHandleSnap?.handleDotStatus)}`);

      const sideDrawerStorage = {
        "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" },
        "fuyu-side-docks": { version: 1, stages: 3, right: { enabled: true, along: 0.5, pinned: true, lastPage: "todo" } },
        "fuyu-island-pages": sideDockPages,
      };
      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=side&edge=right`, { catalog: expected.catalog, windowLabel: "side-right", storage: sideDrawerStorage });
      const sideTodoSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(snap?.ready && runners.some((r) => r.id === "todos.runner" && !r.placeholder) && (snap?.bodyText ?? "").includes("冒烟测试待办")), value: snap };
      }, 4_000);
      if (collectMetrics) metrics.sideDockTodoOpen = server.jsMetrics();
      const sideTodoPaths = server.jsPaths();
      checkWindowHealth(failures, "side-dock", sideTodoSnap, session);
      checkExactRealSlot(failures, "side-dock (todo) mounted island.runner/v1", sideTodoSnap?.mountedBySlot?.["island.runner/v1"], expectedSideRunners);
      if (!(sideTodoSnap?.bodyText ?? "").includes("冒烟测试待办")) failures.push("side-dock (todo): TodoIslandPage did not render todo items");

      await evalJson(session, `(() => { const b = document.querySelectorAll(".side-dock-strip__btn:not(.side-dock-strip__btn--action)"); if (b[1]) b[1].click(); return b.length; })()`);
      const sideCalSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(runners.some((r) => r.id === "calendar.runner" && !r.placeholder) && (snap?.bodyText ?? "").includes("冒烟测试会议")), value: snap };
      }, 4_000);
      if (collectMetrics) metrics.sideDockAfterSwitchCalendar = server.jsMetrics();
      checkExactRealSlot(failures, "side-dock (switch -> calendar) mounted island.runner/v1", sideCalSnap?.mountedBySlot?.["island.runner/v1"], expectedSideRunners);
      if (!(sideCalSnap?.bodyText ?? "").includes("冒烟测试会议")) failures.push("side-dock (switch -> calendar): CalendarPanel did not render calendar event");

      if (checkDisabledChunks) {
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/?window=side&edge=right`, { catalog: expected.catalog, windowLabel: "side-right", disabledIds: ["todos", "actions"], storage: sideDrawerStorage });
        await pollUntil(async () => {
          const snap = await evalJson(session, "window.__fuyuInspectSlots()");
          const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
          return { ok: Boolean(snap?.ready && runners.some((r) => r.id === "calendar.runner" && !r.placeholder)), value: snap };
        }, 4_000);
        await sleep(120);
        checkZeroDisabledFeatureChunks(failures, "side-dock (todos+actions off)", chunkIndex, expected.catalog, ["todos", "actions"], sideTodoPaths, server.jsPaths(), { includeShellTodosGate: false });
        if (collectMetrics) metrics.sideDockTodosActionsOff = server.jsMetrics();
      }

      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=desktop-widgets`, {
        catalog: expected.catalog, windowLabel: "desktop-widgets",
        storage: {
          "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" },
          "fuyu-desktop-widgets": { enabled: true, monitorKey: null, locked: false, opacity: 88, widgets: [{ id: "todos", widgetId: "todos", size: "m", x: 40, y: 40 }] },
        },
      });
      const dwTodoSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(snap?.ready && runners.some((r) => r.id === "todos.runner" && !r.placeholder) && (snap?.bodyText ?? "").includes("冒烟测试待办")), value: snap };
      }, 4_000);
      if (collectMetrics) metrics.desktopWidgetsOneCard = server.jsMetrics();
      checkWindowHealth(failures, "desktop-widgets", dwTodoSnap, session);
      checkExactRealSlot(failures, "desktop-widgets (todos card) mounted island.runner/v1", dwTodoSnap?.mountedBySlot?.["island.runner/v1"], ["todos.runner"]);
      checkExactRealSlot(failures, "desktop-widgets (todos card) mounted island.widget/v1", dwTodoSnap?.mountedBySlot?.["island.widget/v1"], ["todos"]);

      await evalJson(session, `(() => {
        const next = { enabled: true, monitorKey: null, locked: false, opacity: 88, widgets: [{ id: "todos", widgetId: "todos", size: "m", x: 40, y: 40 }, { id: "next-meeting", widgetId: "next-meeting", size: "m", x: 360, y: 40 }] };
        localStorage.setItem("fuyu-desktop-widgets", JSON.stringify(next));
        window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-desktop-widgets" }));
        return true;
      })()`);
      const dwAddedCalSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(runners.some((r) => r.id === "calendar.runner" && !r.placeholder) && (snap?.bodyText ?? "").includes("冒烟测试会议")), value: snap };
      }, 4_000);
      checkExactRealSlot(failures, "desktop-widgets (after adding calendar card) mounted island.runner/v1", dwAddedCalSnap?.mountedBySlot?.["island.runner/v1"], ["calendar.runner", "todos.runner"]);
      checkExactRealSlot(failures, "desktop-widgets (after adding calendar card) mounted island.widget/v1", dwAddedCalSnap?.mountedBySlot?.["island.widget/v1"], ["next-meeting", "todos"]);
      if (!(dwAddedCalSnap?.bodyText ?? "").includes("冒烟测试会议")) failures.push("desktop-widgets (after adding calendar card): calendar card did not receive event data");

      if (collectMetrics) {
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/?window=desktop-widgets`, {
          catalog: expected.catalog, windowLabel: "desktop-widgets",
          storage: { "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" }, "fuyu-desktop-widgets": { enabled: true, monitorKey: null, locked: false, opacity: 88, widgets: [] } },
        });
        await pollUntil(async () => { const snap = await evalJson(session, "window.__fuyuInspectSlots()"); return { ok: Boolean(snap?.ready), value: snap }; }, 5_000);
        await sleep(150);
        metrics.desktopWidgetsEmptyFirstScreen = server.jsMetrics();
      }

      if (collectMetrics || checkDisabledChunks) {
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/?window=desktop-widgets`, { catalog: expected.catalog, windowLabel: "desktop-widgets", storage: THREE_CARDS_STORAGE });
        await pollUntil(async () => {
          const snap = await evalJson(session, "window.__fuyuInspectSlots()");
          return { ok: (snap?.mountedBySlot?.["island.widget/v1"] ?? []).filter((w) => !w.placeholder).length === 3, value: snap };
        }, 5_000);
        await sleep(150);
        const dwThreePaths = server.jsPaths();
        if (collectMetrics) metrics.desktopWidgetsThreeCards = server.jsMetrics();
        if (checkDisabledChunks) {
          server.resetRequests();
          await openWithSeed(session, `${baseUrl}/?window=desktop-widgets`, {
            catalog: expected.catalog, windowLabel: "desktop-widgets", disabledIds: ["calendar"], storage: THREE_CARDS_STORAGE,
          });
          await pollUntil(async () => {
            const snap = await evalJson(session, "window.__fuyuInspectSlots()");
            return { ok: (snap?.mountedBySlot?.["island.widget/v1"] ?? []).filter((w) => !w.placeholder).length === 2, value: snap };
          }, 5_000);
          await sleep(120);
          checkZeroDisabledFeatureChunks(failures, "desktop-widgets (calendar off)", chunkIndex, expected.catalog, ["calendar"], dwThreePaths, server.jsPaths());
          if (collectMetrics) metrics.desktopWidgetsThreeCardsCalendarOff = server.jsMetrics();
        }
      }

      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=settings`, { catalog: expected.catalog, windowLabel: "settings", storage: { "fuyu-locale": "zh-CN", "fuyu-settings-layout": "classic" } });
      const settingsSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["settings.runner/v1"] ?? [];
        return { ok: Boolean(snap?.ready && runners.length === expected.settingsRunners.length && runners.every((r) => !r.placeholder)), value: snap };
      }, 6_000);
      if (collectMetrics) metrics.settingsOverview = server.jsMetrics();
      checkWindowHealth(failures, "settings", settingsSnap, session);
      checkExactRealSlot(failures, "settings mounted settings.runner/v1", settingsSnap?.mountedBySlot?.["settings.runner/v1"], expected.settingsRunners);
      checkExactRealSlot(failures, "settings registered settings.category/v1", settingsSnap?.registeredBySlot?.["settings.category/v1"], expected.settingsCategories, { allowPlaceholdersFor: new Set(expected.settingsLazyCategoryIds) });
      const regSections = settingsSnap?.registeredBySlot?.["settings.section/v1"] ?? [];
      const expectedSectionSet = new Set(expected.settingsSections);
      checkExactRealSlot(failures, "settings registered feature settings.section/v1", regSections.filter((s) => expectedSectionSet.has(s.id)), expected.settingsSections, { allowPlaceholdersFor: new Set(expected.settingsLazySectionIds) });

      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=settings`, { catalog: expected.catalog, windowLabel: "settings", storage: { "fuyu-locale": "zh-CN", "fuyu-settings-layout": "classic" }, focusSection: "sync" });
      const syncSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        return { ok: (snap?.mountedBySlot?.["settings.category/v1"] ?? []).some((c) => c.id === "generalSync" && !c.placeholder), value: snap };
      }, 6_000);
      const stSyncPaths = server.jsPaths();
      if (collectMetrics) metrics.settingsSyncPage = server.jsMetrics();
      if (!(syncSnap?.mountedBySlot?.["settings.category/v1"] ?? []).some((c) => c.id === "generalSync" && !c.placeholder)) {
        failures.push("settings (focus=sync): page-only category generalSync did not mount real component");
      }

      if (checkDisabledChunks) {
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/?window=settings`, {
          catalog: expected.catalog, windowLabel: "settings", disabledIds: ["todos", "sync"],
          storage: { "fuyu-locale": "zh-CN", "fuyu-settings-layout": "classic" }, focusSection: "sync",
        });
        await pollUntil(async () => {
          const snap = await evalJson(session, "window.__fuyuInspectSlots()");
          const runners = snap?.mountedBySlot?.["settings.runner/v1"] ?? [];
          return { ok: Boolean(snap?.ready && runners.length >= expected.settingsRunners.length - 2 && runners.every((r) => !r.placeholder)), value: snap };
        }, 6_000);
        await sleep(120);
        checkZeroDisabledFeatureChunks(failures, "settings (todos+sync off)", chunkIndex, expected.catalog, ["todos", "sync"], stSyncPaths, server.jsPaths());
        if (collectMetrics) metrics.settingsTodosSyncOff = server.jsMetrics();
      }

      if (checkExtraWindows) {
        for (const extra of EXTRA_WINDOWS) {
          server.resetRequests();
          await openWithSeed(session, `${baseUrl}/${extra.query}`, {
            catalog: expected.catalog, windowLabel: extra.label, storage: { "fuyu-locale": "zh-CN" },
          });
          const snap = await pollUntil(async () => { const st = await evalJson(session, "window.__fuyuInspectSlots()"); return { ok: Boolean(st?.ready), value: st }; }, 6_000);
          await sleep(80);
          checkWindowHealth(failures, extra.name, snap, session);
        }
      }
    });
  } finally {
    await server.close();
    if (tempDir) rmSync(tempDir, { recursive: true, force: true });
  }

  return { ok: failures.length === 0, failures, metrics };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const flagValue = (flag) => { const idx = args.indexOf(flag); return idx !== -1 ? args[idx + 1] : undefined; };
  const gitRef = flagValue("--git-ref");
  const collectMetrics = args.includes("--metrics");
  const metricsOnly = args.includes("--metrics-only");
  let exported = null;
  try {
    let rootDir = ROOT;
    const distDir = flagValue("--dist") ? path.resolve(flagValue("--dist")) : undefined;
    if (gitRef) { exported = exportGitRefTree(ROOT, gitRef); rootDir = exported.treeDir; }
    else if (args.includes("--build") && distDir) await buildProductionDist(rootDir, distDir);
    const result = await runDistWindowSmoke({ rootDir, distDir, collectMetrics: collectMetrics || metricsOnly, checkDisabledChunks: !metricsOnly, checkExtraWindows: !metricsOnly });
    if (collectMetrics || metricsOnly) console.log(JSON.stringify(result.metrics, null, 2));
    if (!result.ok && !metricsOnly) { for (const f of result.failures) console.error(`FAIL ${f}`); process.exit(1); }
    if (!metricsOnly) console.log("PASS dist-window-smoke: all 9 production windows mounted cleanly, real runners/slots verified, and disabled feature chunks had 0 requests.");
  } finally {
    if (exported) rmSync(exported.baseDir, { recursive: true, force: true });
  }
}
