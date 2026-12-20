import { existsSync, mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { buildInitScript, computeExpectedDefaultSlots, createDistServer } from "./distWindowSmokeEnv.mjs";
import { withBrowser } from "./run-regression.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function evalJson(session, expression) {
  const { result, exceptionDetails } = await session.send("Runtime.evaluate", {
    expression: `JSON.stringify(${expression})`,
    awaitPromise: true,
    returnByValue: true,
  });
  if (exceptionDetails) {
    throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text ?? "Runtime.evaluate failed");
  }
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

function checkExactRealSlot(failures, label, entries, expectedIds, { allowPlaceholdersFor = new Set() } = {}) {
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

async function openWithSeed(session, url, initOpts) {
  await session.freshPage();
  await session.send("Page.addScriptToEvaluateOnNewDocument", { source: buildInitScript(initOpts) });
  await session.send("Page.navigate", { url });
}

export async function buildProductionDist(rootDir = ROOT, outDir) {
  const { build } = await import("vite");
  await build({
    root: rootDir,
    configFile: path.join(rootDir, "src/desktop/ui/vite.config.ts"),
    logLevel: "error",
    build: { outDir, emptyOutDir: true },
  });
}

export async function runDistWindowSmoke({ rootDir = ROOT, distDir, collectMetrics = false } = {}) {
  const expected = computeExpectedDefaultSlots(rootDir);
  let tempDir = null;
  let targetDist = distDir;
  if (!targetDist) {
    tempDir = mkdtempSync(path.join(os.tmpdir(), "fuyu-dist-smoke-"));
    targetDist = tempDir;
    await buildProductionDist(rootDir, targetDist);
  } else if (!existsSync(path.join(targetDist, "index.html"))) {
    throw new Error(`No index.html in dist directory: ${targetDist}`);
  }

  const server = createDistServer(targetDist);
  const baseUrl = await server.listen();
  const failures = [];
  const metrics = {};

  try {
    await withBrowser(async (session) => {
      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/`, {
        catalog: expected.catalog,
        windowLabel: "main",
        storage: { "fuyu-locale": "zh-CN" },
      });
      const coldState = await pollUntil(async () => {
        const st = await evalJson(session, "window.__fuyuSmokeState()");
        return { ok: Boolean(st?.firstFrameNotified), value: st };
      }, 10_000);
      if (!coldState?.firstFrameNotified) failures.push("island: notify_island_first_frame was not called");
      if (collectMetrics) metrics.islandColdFirstFrame = server.firstFrameJsMetrics();
      await sleep(150);
      const islandSnap = await evalJson(session, "window.__fuyuInspectSlots()");
      if (!islandSnap?.ready || islandSnap.crashed) failures.push("island: window failed to mount or crashed");
      if (session.errors.length > 0) failures.push(`island: runtime exception: ${session.errors[0]}`);
      if (islandSnap?.boundaryErrors?.length) failures.push(`island: slot error: ${islandSnap.boundaryErrors.join("; ")}`);

      checkExactRealSlot(failures, "island mounted island.runner/v1", islandSnap?.mountedBySlot?.["island.runner/v1"], expected.islandBySlot["island.runner/v1"] ?? []);
      for (const [slotName, expIds] of Object.entries(expected.islandBySlot)) {
        checkExactRealSlot(failures, `island registered ${slotName}`, islandSnap?.registeredBySlot?.[slotName], expIds);
      }

      if (collectMetrics) {
        const switchCache = Object.fromEntries(expected.catalog.map((p) => [p.id, p.defaultOff !== true]));
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/`, {
          catalog: expected.catalog,
          windowLabel: "main",
          storage: { "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" }, "fuyu-builtin-switches-cache": switchCache },
        });
        await pollUntil(async () => {
          const st = await evalJson(session, "window.__fuyuSmokeState()");
          return { ok: Boolean(st?.firstFrameNotified), value: st };
        }, 10_000);
        metrics.islandWarmFirstFrame = server.firstFrameJsMetrics();
      }

      const sideDockPages = { version: 1, order: ["todo", "calendar", "clipboard"], hidden: [], placement: { todo: "right", calendar: "right", clipboard: "right" } };
      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=side&edge=right`, {
        catalog: expected.catalog,
        windowLabel: "side-right",
        storage: {
          "fuyu-locale": "zh-CN",
          "fuyu-settings": { islandMotion: "none" },
          "fuyu-side-docks": { version: 1, stages: 3, right: { enabled: true, along: 0.5, pinned: true, lastPage: "todo" } },
          "fuyu-island-pages": sideDockPages,
        },
      });
      const sideTodoSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(snap?.ready && runners.some((r) => r.id === "todos.runner" && !r.placeholder) && (snap?.bodyText ?? "").includes("冒烟测试待办")), value: snap };
      }, 3_500);
      if (collectMetrics) metrics.sideDockTodoOpen = server.jsMetrics();
      if (!sideTodoSnap?.ready || sideTodoSnap.crashed) failures.push("side-dock: window failed to mount or crashed");
      if (session.errors.length > 0) failures.push(`side-dock: runtime exception: ${session.errors[0]}`);
      if (sideTodoSnap?.boundaryErrors?.length) failures.push(`side-dock: slot error: ${sideTodoSnap.boundaryErrors.join("; ")}`);
      const todoRunner = (sideTodoSnap?.mountedBySlot?.["island.runner/v1"] ?? []).find((r) => r.id === "todos.runner");
      if (!todoRunner) failures.push("side-dock (todo): todos.runner not mounted");
      else if (todoRunner.placeholder) failures.push("side-dock (todo): todos.runner is a lazy placeholder instead of real runner");
      else checkExactRealSlot(failures, "side-dock (todo) mounted island.runner/v1", sideTodoSnap?.mountedBySlot?.["island.runner/v1"], ["todos.runner"]);
      if (!(sideTodoSnap?.bodyText ?? "").includes("冒烟测试待办")) {
        failures.push(`side-dock (todo): TodoIslandPage did not render todo items (pages=${JSON.stringify(sideTodoSnap?.mountedBySlot?.["island.page/v1"] ?? [])}, text=${JSON.stringify((sideTodoSnap?.bodyText ?? "").slice(0, 120))})`);
      }

      await evalJson(session, `(() => { const b = document.querySelectorAll(".side-dock-strip__btn:not(.side-dock-strip__btn--action)"); if (b[1]) b[1].click(); return b.length; })()`);
      const sideCalSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(runners.some((r) => r.id === "calendar.runner" && !r.placeholder) && (snap?.bodyText ?? "").includes("冒烟测试会议")), value: snap };
      }, 3_500);
      if (collectMetrics) metrics.sideDockAfterSwitchCalendar = server.jsMetrics();
      const calRunner = (sideCalSnap?.mountedBySlot?.["island.runner/v1"] ?? []).find((r) => r.id === "calendar.runner");
      if (!calRunner) failures.push("side-dock (switch -> calendar): calendar.runner not mounted after page switch");
      else if (calRunner.placeholder) failures.push("side-dock (switch -> calendar): calendar.runner is a lazy placeholder instead of real runner");
      else checkExactRealSlot(failures, "side-dock (switch -> calendar) mounted island.runner/v1", sideCalSnap?.mountedBySlot?.["island.runner/v1"], ["calendar.runner"]);
      if (!(sideCalSnap?.bodyText ?? "").includes("冒烟测试会议")) failures.push("side-dock (switch -> calendar): CalendarPanel did not render calendar event from calendar.runner");

      if (collectMetrics) {
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/?window=side&edge=right`, {
          catalog: expected.catalog,
          windowLabel: "side-right",
          storage: {
            "fuyu-locale": "zh-CN",
            "fuyu-settings": { islandMotion: "none" },
            "fuyu-side-docks": { version: 1, stages: 3, right: { enabled: true, along: 0.5, pinned: false, lastPage: "todo" } },
            "fuyu-island-pages": sideDockPages,
          },
        });
        await pollUntil(async () => { const snap = await evalJson(session, "window.__fuyuInspectSlots()"); return { ok: Boolean(snap?.ready), value: snap }; }, 5_000);
        await sleep(150);
        metrics.sideDockHandleFirstScreen = server.jsMetrics();
      }

      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=desktop-widgets`, {
        catalog: expected.catalog,
        windowLabel: "desktop-widgets",
        storage: {
          "fuyu-locale": "zh-CN",
          "fuyu-settings": { islandMotion: "none" },
          "fuyu-desktop-widgets": { enabled: true, monitorKey: null, locked: false, opacity: 88, widgets: [{ id: "todos", widgetId: "todos", size: "m", x: 40, y: 40 }] },
        },
      });
      const dwTodoSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["island.runner/v1"] ?? [];
        return { ok: Boolean(snap?.ready && runners.some((r) => r.id === "todos.runner" && !r.placeholder) && (snap?.bodyText ?? "").includes("冒烟测试待办")), value: snap };
      }, 3_500);
      if (collectMetrics) metrics.desktopWidgetsOneCard = server.jsMetrics();
      if (!dwTodoSnap?.ready || dwTodoSnap.crashed) failures.push("desktop-widgets: window failed to mount or crashed");
      if (session.errors.length > 0) failures.push(`desktop-widgets: runtime exception: ${session.errors[0]}`);
      if (dwTodoSnap?.boundaryErrors?.length) failures.push(`desktop-widgets: slot error: ${dwTodoSnap.boundaryErrors.join("; ")}`);
      checkExactRealSlot(failures, "desktop-widgets (todos card) mounted island.runner/v1", dwTodoSnap?.mountedBySlot?.["island.runner/v1"], ["todos.runner"]);
      checkExactRealSlot(failures, "desktop-widgets (todos card) mounted island.widget/v1", dwTodoSnap?.mountedBySlot?.["island.widget/v1"], ["todos"]);
      if (!(dwTodoSnap?.bodyText ?? "").includes("冒烟测试待办")) failures.push("desktop-widgets (todos card): TodoWidget did not receive todo data from todos.runner");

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
      }, 3_500);
      checkExactRealSlot(failures, "desktop-widgets (after adding calendar card) mounted island.runner/v1", dwAddedCalSnap?.mountedBySlot?.["island.runner/v1"], ["calendar.runner", "todos.runner"]);
      checkExactRealSlot(failures, "desktop-widgets (after adding calendar card) mounted island.widget/v1", dwAddedCalSnap?.mountedBySlot?.["island.widget/v1"], ["next-meeting", "todos"]);
      if (!(dwAddedCalSnap?.bodyText ?? "").includes("冒烟测试会议")) failures.push("desktop-widgets (after adding calendar card): calendar card did not receive event data from calendar.runner");

      if (collectMetrics) {
        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/?window=desktop-widgets`, {
          catalog: expected.catalog,
          windowLabel: "desktop-widgets",
          storage: { "fuyu-locale": "zh-CN", "fuyu-settings": { islandMotion: "none" }, "fuyu-desktop-widgets": { enabled: true, monitorKey: null, locked: false, opacity: 88, widgets: [] } },
        });
        await pollUntil(async () => { const snap = await evalJson(session, "window.__fuyuInspectSlots()"); return { ok: Boolean(snap?.ready), value: snap }; }, 5_000);
        await sleep(150);
        metrics.desktopWidgetsEmptyFirstScreen = server.jsMetrics();

        server.resetRequests();
        await openWithSeed(session, `${baseUrl}/?window=desktop-widgets`, {
          catalog: expected.catalog,
          windowLabel: "desktop-widgets",
          storage: {
            "fuyu-locale": "zh-CN",
            "fuyu-settings": { islandMotion: "none" },
            "fuyu-desktop-widgets": {
              enabled: true, monitorKey: null, locked: false, opacity: 88,
              widgets: [
                { id: "todos", widgetId: "todos", size: "m", x: 40, y: 40 },
                { id: "month-calendar", widgetId: "month-calendar", size: "l", x: 340, y: 40 },
                { id: "pomodoro", widgetId: "pomodoro", size: "s", x: 700, y: 40 },
              ],
            },
          },
        });
        await pollUntil(async () => {
          const snap = await evalJson(session, "window.__fuyuInspectSlots()");
          const widgets = snap?.mountedBySlot?.["island.widget/v1"] ?? [];
          return { ok: widgets.filter((w) => !w.placeholder).length === 3, value: snap };
        }, 5_000);
        await sleep(150);
        metrics.desktopWidgetsThreeCards = server.jsMetrics();
      }

      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=settings`, {
        catalog: expected.catalog,
        windowLabel: "settings",
        storage: { "fuyu-locale": "zh-CN", "fuyu-settings-layout": "classic" },
      });
      const settingsSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const runners = snap?.mountedBySlot?.["settings.runner/v1"] ?? [];
        return { ok: Boolean(snap?.ready && runners.length === expected.settingsRunners.length && runners.every((r) => !r.placeholder)), value: snap };
      }, 6_000);
      if (collectMetrics) metrics.settingsOverview = server.jsMetrics();
      if (!settingsSnap?.ready || settingsSnap.crashed) failures.push("settings: window failed to mount or crashed");
      if (session.errors.length > 0) failures.push(`settings: runtime exception: ${session.errors[0]}`);
      if (settingsSnap?.boundaryErrors?.length) failures.push(`settings: slot error: ${settingsSnap.boundaryErrors.join("; ")}`);
      checkExactRealSlot(failures, "settings mounted settings.runner/v1", settingsSnap?.mountedBySlot?.["settings.runner/v1"], expected.settingsRunners);
      const pageOnlyCats = new Set(["actions", "aiServices", "shelf", "music", "musicLyrics", "musicLyricsStyle", "generalSync"]);
      checkExactRealSlot(failures, "settings registered settings.category/v1", settingsSnap?.registeredBySlot?.["settings.category/v1"], expected.settingsCategories, { allowPlaceholdersFor: pageOnlyCats });

      server.resetRequests();
      await openWithSeed(session, `${baseUrl}/?window=settings`, {
        catalog: expected.catalog,
        windowLabel: "settings",
        storage: { "fuyu-locale": "zh-CN", "fuyu-settings-layout": "classic" },
        focusSection: "sync",
      });
      const syncSnap = await pollUntil(async () => {
        const snap = await evalJson(session, "window.__fuyuInspectSlots()");
        const cats = snap?.mountedBySlot?.["settings.category/v1"] ?? [];
        return { ok: cats.some((c) => c.id === "generalSync" && !c.placeholder), value: snap };
      }, 6_000);
      if (collectMetrics) metrics.settingsSyncPage = server.jsMetrics();
      if (!(syncSnap?.mountedBySlot?.["settings.category/v1"] ?? []).some((c) => c.id === "generalSync" && !c.placeholder)) {
        failures.push("settings (focus=sync): page-only category generalSync did not mount real component");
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
  const distIdx = args.indexOf("--dist");
  const distDir = distIdx !== -1 ? path.resolve(args[distIdx + 1]) : undefined;
  const collectMetrics = args.includes("--metrics");
  const metricsOnly = args.includes("--metrics-only");
  if (args.includes("--build") && distDir) await buildProductionDist(ROOT, distDir);
  const result = await runDistWindowSmoke({ distDir, collectMetrics: collectMetrics || metricsOnly });
  if (collectMetrics || metricsOnly) console.log(JSON.stringify(result.metrics, null, 2));
  if (!result.ok && !metricsOnly) {
    for (const f of result.failures) console.error(`FAIL ${f}`);
    process.exit(1);
  }
  if (!metricsOnly) console.log("PASS dist-window-smoke: all 4 production windows mounted real runners and slot items.");
}
