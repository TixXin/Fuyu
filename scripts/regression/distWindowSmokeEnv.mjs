import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, statSync, symlinkSync } from "node:fs";
import { createServer } from "node:http";
import os from "node:os";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { analyzeModule, extractSlotRegistrations } from "../../tests/unit/plugin/builtinSlotAst.mjs";
import { BUILTIN_CATEGORIES } from "../../src/desktop/ui/features/plugin-kernel/settingsCategories.ts";

export const CHUNK_INDEX_FILE = ".fuyu-chunk-modules.json";

const MIME = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8", ".json": "application/json; charset=utf-8", ".svg": "image/svg+xml",
  ".png": "image/png", ".woff2": "font/woff2", ".woff": "font/woff", ".ttf": "font/ttf",
};

export function loadChunkIndex(distDir) {
  const file = path.join(distDir, CHUNK_INDEX_FILE);
  return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null;
}

export function findChunkCycles(chunkIndex) {
  if (!chunkIndex) return [];
  const state = new Map();
  const stack = [];
  const cycles = [];
  const seenKeys = new Set();
  const visit = (node) => {
    state.set(node, 1);
    stack.push(node);
    for (const dep of chunkIndex[node]?.imports ?? []) {
      if (!(dep in chunkIndex)) continue;
      const st = state.get(dep) ?? 0;
      if (st === 1) {
        const cycle = [...stack.slice(stack.indexOf(dep)), dep];
        const minNode = [...cycle.slice(0, -1)].sort()[0];
        const rotIdx = cycle.indexOf(minNode);
        const canonical = [...cycle.slice(rotIdx, -1), ...cycle.slice(0, rotIdx), minNode].join(" -> ");
        if (!seenKeys.has(canonical)) { seenKeys.add(canonical); cycles.push(cycle); }
      } else if (st === 0) visit(dep);
    }
    stack.pop();
    state.set(node, 2);
  };
  for (const node of Object.keys(chunkIndex).sort()) if ((state.get(node) ?? 0) === 0) visit(node);
  return cycles;
}

export function featureOwnedChunksFor(chunkIndex, root, { includeShellTodosGate = true } = {}) {
  const owned = new Set();
  if (!chunkIndex) return owned;
  const shellClosure = new Set();
  if (!includeShellTodosGate && root === "todos") {
    const queue = Object.entries(chunkIndex)
      .filter(([, info]) => (info?.modules ?? []).some((m) => /\/src\/desktop\/ui\/features\/todos\/(?:TodosGate\.tsx|todoMigration\.ts)$/.test(m)))
      .map(([p]) => p);
    for (const p of queue) shellClosure.add(p);
    while (queue.length > 0) {
      const cur = queue.pop();
      for (const dep of chunkIndex[cur]?.imports ?? []) {
        if (!shellClosure.has(dep) && dep in chunkIndex) { shellClosure.add(dep); queue.push(dep); }
      }
    }
  }
  const marker = `/src/desktop/ui/features/${root}/`;
  const eagerMetaRe = new RegExp(`/src/desktop/ui/features/${root}/plugin/(?:widgets|page|owner)\\.ts$`);
  for (const [chunkPath, info] of Object.entries(chunkIndex)) {
    if (shellClosure.has(chunkPath)) continue;
    if ((info?.modules ?? []).some((mod) => mod.includes(marker) && !eagerMetaRe.test(mod))) owned.add(chunkPath);
  }
  return owned;
}

export function createDistServer(distDir) {
  const requests = [];
  let firstFrameRequests = null;
  const sizeCache = new Map();
  const readInfo = (pathname) => {
    if (sizeCache.has(pathname)) return sizeCache.get(pathname);
    const rel = pathname === "/" ? "index.html" : pathname.replace(/^\/+/, "");
    const target = path.resolve(distDir, rel);
    if (!target.startsWith(path.resolve(distDir)) || !existsSync(target) || statSync(target).isDirectory()) return null;
    const body = readFileSync(target);
    const ext = path.extname(target).toLowerCase();
    const isJs = ext === ".js" || ext === ".mjs";
    const info = { pathname, ext, isJs, body, rawBytes: body.length, gzipBytes: isJs ? gzipSync(body).length : 0 };
    sizeCache.set(pathname, info);
    return info;
  };
  const summarize = (paths) => {
    const seen = new Set();
    let rawBytes = 0, gzipBytes = 0;
    for (const p of paths) {
      if (seen.has(p)) continue;
      const info = readInfo(p);
      if (!info?.isJs) continue;
      seen.add(p); rawBytes += info.rawBytes; gzipBytes += info.gzipBytes;
    }
    return { chunks: seen.size, rawBytes, gzipBytes };
  };
  const uniqueJsPaths = (paths) => [...new Set(paths.filter((p) => readInfo(p)?.isJs))].sort();
  const server = createServer((req, res) => {
    const rawUrl = req.url ?? "/";
    const q = rawUrl.indexOf("?");
    const pathname = decodeURIComponent(q === -1 ? rawUrl : rawUrl.slice(0, q));
    if (pathname === "/__milestone/first_frame") { firstFrameRequests ??= [...requests]; res.writeHead(204); res.end(); return; }
    const info = readInfo(pathname);
    if (!info) { res.writeHead(404); res.end("Not found"); return; }
    requests.push(pathname);
    res.writeHead(200, { "content-type": MIME[info.ext] ?? "application/octet-stream", "cache-control": "no-store" });
    res.end(info.body);
  });
  return {
    resetRequests() { requests.length = 0; firstFrameRequests = null; },
    jsPaths() { return uniqueJsPaths(requests); },
    jsMetrics() { return summarize(requests); },
    firstFrameJsMetrics() { return summarize(firstFrameRequests ?? requests); },
    listen: () => new Promise((resolve, reject) => { server.once("error", reject); server.listen(0, "127.0.0.1", () => resolve(`http://127.0.0.1:${server.address().port}`)); }),
    close: () => new Promise((resolve) => { server.closeAllConnections?.(); server.close(() => resolve()); }),
  };
}

export function exportGitRefTree(repoRoot, gitRef) {
  const baseDir = realpathSync(mkdtempSync(path.join(os.tmpdir(), "fuyu-gitref-")));
  const tarPath = path.join(baseDir, "tree.tar");
  const treeDir = path.join(baseDir, "tree");
  mkdirSync(treeDir, { recursive: true });
  execFileSync("git", ["archive", "--format=tar", "-o", tarPath, gitRef], { cwd: repoRoot });
  execFileSync("tar", ["-xf", "../tree.tar"], { cwd: treeDir });
  const srcModules = path.join(repoRoot, "node_modules");
  const dstModules = path.join(treeDir, "node_modules");
  mkdirSync(dstModules, { recursive: true });
  for (const name of readdirSync(srcModules)) {
    if (name === "@fuyu") continue;
    const src = path.join(srcModules, name);
    const dst = path.join(dstModules, name);
    if (statSync(src).isDirectory()) symlinkSync(src, dst, "junction");
    else if (lstatSync(src).isFile()) copyFileSync(src, dst);
  }
  const fuyuScope = path.join(dstModules, "@fuyu");
  mkdirSync(fuyuScope, { recursive: true });
  const pkgsDir = path.join(treeDir, "packages");
  if (existsSync(pkgsDir)) {
    for (const dir of readdirSync(pkgsDir)) {
      const pkgJson = path.join(pkgsDir, dir, "package.json");
      if (!existsSync(pkgJson)) continue;
      const pkgName = JSON.parse(readFileSync(pkgJson, "utf8")).name;
      if (typeof pkgName === "string" && pkgName.startsWith("@fuyu/")) {
        symlinkSync(path.join(pkgsDir, dir), path.join(fuyuScope, pkgName.slice("@fuyu/".length)), "junction");
      }
      const subNm = path.join(repoRoot, "packages", dir, "node_modules");
      if (existsSync(subNm)) symlinkSync(subNm, path.join(pkgsDir, dir, "node_modules"), "junction");
    }
  }
  const cordisDir = path.join(treeDir, "vendor/cordis");
  if (existsSync(cordisDir)) {
    for (const dir of readdirSync(cordisDir)) {
      const subNm = path.join(repoRoot, "vendor/cordis", dir, "node_modules");
      if (existsSync(subNm) && existsSync(path.join(cordisDir, dir))) {
        symlinkSync(subNm, path.join(cordisDir, dir, "node_modules"), "junction");
      }
    }
  }
  return { baseDir, treeDir };
}

export function computeExpectedDefaultSlots(rootDir) {
  const featuresDir = path.join(rootDir, "src/desktop/ui/features");
  const windowsDir = path.join(rootDir, "src/desktop/ui/windows");
  const catalog = JSON.parse(readFileSync(path.join(featuresDir, "builtins.json"), "utf8"));
  const defaultOff = new Set(catalog.plugins.filter((p) => p.defaultOff === true).map((p) => p.id));
  const isEnabled = (owner) => owner === null || !defaultOff.has(owner);
  const dirs = readdirSync(featuresDir, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort();
  const islandSlots = new Map();
  const addIsland = (slot, id) => {
    if (id.startsWith("`")) return;
    let set = islandSlots.get(slot);
    if (!set) { set = new Set(); islandSlots.set(slot, set); }
    set.add(id);
  };
  for (const dir of dirs) {
    for (const fileName of ["runners.tsx", "island.tsx", "line.tsx", "side.tsx", "overlay.tsx"]) {
      const file = path.join(featuresDir, dir, "plugin", fileName);
      if (!existsSync(file)) continue;
      for (const reg of extractSlotRegistrations(file, { allowDynamicIds: fileName === "island.tsx" })) {
        if (isEnabled(reg.owner)) addIsland(reg.slot, reg.id);
      }
    }
    const widgetsMeta = path.join(featuresDir, dir, "plugin", "widgets.ts");
    if (existsSync(widgetsMeta)) {
      for (const w of analyzeModule(widgetsMeta).widgetArrays.get("islandWidgets") ?? []) {
        if (isEnabled(w.owner)) addIsland("island.widget/v1", w.id);
      }
    }
  }
  const surfaceRunner = path.join(featuresDir, "plugin-kernel/plugin/surfaceRunner.tsx");
  if (existsSync(surfaceRunner)) {
    for (const reg of extractSlotRegistrations(surfaceRunner)) if (isEnabled(reg.owner)) addIsland(reg.slot, reg.id);
  }
  for (const rel of ["island/slots/collapsed.tsx", "island/slots/header.tsx", "island/islandNotice.tsx"]) {
    for (const reg of extractSlotRegistrations(path.join(windowsDir, rel))) if (isEnabled(reg.owner)) addIsland(reg.slot, reg.id);
  }
  addIsland("island.page/v1", "panel:fuyu");
  addIsland("island.header/v1", "panel-pager");
  addIsland("island.header/v1", "panel-layout");

  const settingsRunners = new Set(["plugins.shortcut-owners"]);
  const settingsRunnerRoots = new Set();
  const settingsCategories = new Set(BUILTIN_CATEGORIES.map((c) => c.id));
  const settingsSections = new Set();
  const settingsLazySectionIds = new Set();
  const settingsLazyCategoryIds = new Set();
  const settingsByDir = dirs.flatMap((dir) => {
    const file = path.join(featuresDir, dir, "plugin", "settings.tsx");
    return existsSync(file) ? [{ dir, regs: extractSlotRegistrations(file, { allowTopLevelHelpers: true }) }] : [];
  });
  for (const { dir, regs } of settingsByDir) {
    if (regs.some((r) => r.slot === "settings.runner/v1" && isEnabled(r.owner))) settingsRunnerRoots.add(dir);
  }
  for (const { dir, regs } of settingsByDir) {
    const lazyRoot = !settingsRunnerRoots.has(dir);
    for (const reg of regs) {
      if (reg.kind === "settingsCategory") {
        if (!isEnabled(reg.owner)) settingsCategories.delete(reg.id);
        else if (lazyRoot) settingsLazyCategoryIds.add(reg.id);
      } else if (reg.slot === "settings.runner/v1" && isEnabled(reg.owner)) settingsRunners.add(reg.id);
      else if (reg.exportName === "islandItemStyles" && reg.styleItem && isEnabled(reg.owner)) {
        const sid = `islandLayout.item.${reg.styleItem}`;
        settingsSections.add(sid); if (lazyRoot) settingsLazySectionIds.add(sid);
      } else if (reg.slot === "settings.section/v1" && reg.id && isEnabled(reg.owner)) {
        settingsSections.add(reg.id); if (lazyRoot) settingsLazySectionIds.add(reg.id);
      }
    }
  }
  return {
    catalog: catalog.plugins,
    islandBySlot: Object.fromEntries([...islandSlots.entries()].map(([slot, set]) => [slot, [...set].sort()])),
    settingsRunners: [...settingsRunners].sort(),
    settingsCategories: [...settingsCategories].sort(),
    settingsSections: [...settingsSections].sort(),
    settingsLazyCategoryIds: [...settingsLazyCategoryIds].sort(),
    settingsLazySectionIds: [...settingsLazySectionIds].sort(),
  };
}

export function buildInitScript({ catalog, windowLabel, storage = {}, focusSection = null, disabledIds = [], agentActive = false }) {
  const disabledSet = new Set(disabledIds);
  const defaultPlugins = catalog.map((p) => ({
    id: p.id,
    kind: p.kind === "essential" ? "essential" : "builtin",
    enabled: p.kind === "essential" ? true : (p.defaultOff !== true && !disabledSet.has(p.id)),
    background: [],
    config: p.id === "messages" ? { qq: true, wechat: true, mail: true } : {},
  }));
  return `(() => {
    const d = new Date();
    const today = \`\${d.getFullYear()}-\${String(d.getMonth() + 1).padStart(2, "0")}-\${String(d.getDate()).padStart(2, "0")}\`;
    const now = d.getTime();
    try {
      localStorage.clear();
      localStorage.setItem("fuyu-current-date", today);
      localStorage.setItem("fuyu-todos", JSON.stringify([{ id: "smoke-todo-1", title: "冒烟测试待办", completed: false, createdAt: now }]));
      const seed = ${JSON.stringify(storage)};
      for (const [k, v] of Object.entries(seed)) localStorage.setItem(k, typeof v === "string" ? v : JSON.stringify(v));
      if (${JSON.stringify(focusSection)}) localStorage.setItem("fuyu-settings-focus", JSON.stringify({ section: ${JSON.stringify(focusSection)}, requestedAt: now }));
    } catch {}
    const plugins = ${JSON.stringify(defaultPlugins)};
    const agentOn = ${JSON.stringify(agentActive)};
    const listeners = new Map();
    const callbacks = new Map();
    let nextCb = 1;
    let firstFrameNotified = false;
    const registerCallback = (cb, once = false) => {
      const id = nextCb++;
      callbacks.set(id, (data) => { if (once) callbacks.delete(id); return cb && cb(data); });
      return id;
    };
    const runCallback = (id, data) => { const fn = callbacks.get(id); if (fn) fn(data); };
    const media = { available: false, audioActive: false, audioPeak: 0, playbackStatus: "unavailable", title: null, artist: null, album: null, thumbnail: null, positionMs: 0, durationMs: 0, canSeek: false, canNext: false, canPrevious: false, shuffleActive: null, canShuffle: false, repeatMode: "unknown", canRepeat: false, volume: -1, sourceApp: null, activeSessionId: null, sessions: [], updatedAt: 0 };
    async function invoke(cmd, args = {}) {
      if (cmd === "plugin:event|listen") { const list = listeners.get(args.event) ?? []; list.push(args.handler); listeners.set(args.event, list); return args.handler; }
      if (cmd === "plugin:event|unlisten") { const list = listeners.get(args.event); if (list) { const idx = list.indexOf(args.id); if (idx !== -1) list.splice(idx, 1); } return null; }
      if (cmd === "plugin:event|emit") { for (const id of listeners.get(args.event) ?? []) runCallback(id, args); return null; }
      switch (cmd) {
        case "notify_island_first_frame":
          if (!firstFrameNotified) { firstFrameNotified = true; try { const xhr = new XMLHttpRequest(); xhr.open("GET", "/__milestone/first_frame", false); xhr.send(); } catch {} }
          return null;
        case "get_builtin_plugins": return plugins.map((p) => ({ ...p, config: { ...p.config } }));
        case "migrate_todos":
        case "get_todos_state": return { revision: 1, notice: null, data: { date: today, todos: [{ id: "smoke-todo-1", title: "冒烟测试待办", completed: false, createdAt: now }], scheduled: [], archives: [], dailyNote: "", activeTodoId: null, notes: [] } };
        case "apply_todos_change": return { revision: 2, conflicts: [], updatedFields: [], data: null };
        case "rollover_todos_day": return { rolledOver: false, revision: 2, data: { date: today, todos: [{ id: "smoke-todo-1", title: "冒烟测试待办", completed: false, createdAt: now }], scheduled: [], archives: [], dailyNote: "", activeTodoId: null, notes: [] }, archivedTodos: [], archivedDailyNote: "", promotedDue: [] };
        case "get_calendar_events": return { events: [{ uid: "smoke-meeting-1", title: "冒烟测试会议", startMs: now + 900000, endMs: now + 2700000, allDay: false, location: null, meetingLink: null, calendar: "工作" }], problems: [], fetchedAt: now, fromMs: now - 86400000, toMs: now + 604800000, sourceCount: 1 };
        case "list_calendar_sources": return [];
        case "read_settings_file": return null;
        case "save_settings_changes": return { keys: null };
        case "keep_original_settings": return null;
        case "get_plugin_host_connection": return { enabled: false, port: null, token: null, generation: null, safeMode: null };
        case "list_plugin_views": return { views: [], status: [] };
        case "list_plugins": return { allowThirdParty: true, nodeAvailable: false, powershellAvailable: true, autoUpdate: false, plugins: [] };
        case "get_launch_at_startup": return false;
        case "get_default_todo_save_directory": return "";
        case "get_data_home": return { home: "C:\\\\Users\\\\demo\\\\.fuyu", defaultHome: "C:\\\\Users\\\\demo\\\\.fuyu", source: "default" };
        case "get_clipboard_history": return { settings: { enabled: true, captureImages: true, maxItems: 100, shortcut: "Ctrl+Shift+V", shortcutEnabled: true }, items: [] };
        case "list_agent_sessions": return agentOn ? [{ id: "smoke-agent-1", provider: "claudeCode", phase: "waiting", title: "等待确认", cwd: "/repo", updatedAt: now }] : [];
        case "get_agent_status": return { codex: { phase: "idle", updatedAt: 0 }, claudeCode: { phase: agentOn ? "running" : "idle", updatedAt: agentOn ? now : 0 }, updatedAt: agentOn ? now : 0, statusPath: "" };
        case "get_media_state": return media;
        case "get_audio_level": return { active: false, peak: 0, updatedAt: 0 };
        case "get_foreground_fullscreen": return { active: false, onIslandMonitor: false };
        case "set_island_interaction": return "disabled";
        case "get_qq_notification_state": return { revision: 1, enabled: true, status: "listening", items: [], error: null };
        case "get_im_sources_state": return [];
        case "set_wechat_expose_ui":
        case "set_wechat_hide_taskbar_button": return { revision: 1, enabled: true, status: "listening", pending: false, lastAttentionAt: null, error: null };
        case "get_qq_mail_state": return [];
        case "has_translation_secret": return false;
        case "read_translation_clipboard": return "";
        case "get_desktop_widgets_status": return { supported: true, open: true, visible: true, suspended: false, monitorKey: "0,0:1920x1080", platform: "windows" };
        case "list_desktop_widget_monitors": return [{ key: "0,0:1920x1080", name: "DISPLAY1", width: 1920, height: 1080, scaleFactor: 1, isPrimary: true }];
        case "get_system_stats": return { cpu: 10, memory: { used: 4000000000, total: 16000000000 }, network: { down: 0, up: 0 }, battery: { percent: 90, charging: false, pluggedIn: false, minutes: 240 } };
        case "get_peripheral_batteries": return [];
        case "get_finished_pomodoros": return [];
        case "get_sync_status": return { phase: "off", folder: null, webdav: null, encryption: { state: "off", hasLocalKey: false, keyId: null }, deviceId: "demo", lastSyncAt: null, lastError: null, confirm: null, categories: [], optionalGroups: [], devices: [], skippedFiles: [] };
        case "get_sync_lan_state": return { running: false, address: null, peers: [], pairing: null, clipPush: false };
        case "update_backup_list": return { backups: [], brokenFiles: [], pendingRestore: null };
        case "get_system_low_power_mode": return false;
        case "get_displays_awake": return true;
        case "screenshot_session": return null;
        case "screenshot_frame": return new ArrayBuffer(16);
        case "screenshot_delay_status": return { active: false, remaining: 0, total: 0 };
        case "screen_recording_status": return { active: false, paused: false, startedAt: null, outputPath: null, mode: null };
        case "screenshot_shortcut_status": return [];
        case "screenshot_history": return [];
        case "plugin:app|version": return "0.3.19-beta.1";
        case "plugin:window|is_visible": return true;
        case "plugin:window|scale_factor": return 1;
        case "plugin:window|outer_position":
        case "plugin:window|inner_position": return { x: 0, y: 0 };
        case "plugin:window|outer_size":
        case "plugin:window|inner_size": return { width: 360, height: 48 };
        case "plugin:window|available_monitors": return [];
        case "updater_configured": return false;
        default: return null;
      }
    }
    window.isTauri = true;
    window.__TAURI_INTERNALS__ = { invoke, transformCallback: registerCallback, unregisterCallback: (id) => callbacks.delete(id), runCallback, callbacks, convertFileSrc: (p) => p, metadata: { currentWindow: { label: ${JSON.stringify(windowLabel)} }, currentWebview: { windowLabel: ${JSON.stringify(windowLabel)}, label: ${JSON.stringify(windowLabel)} } } };
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_e, id) => callbacks.delete(id) };
    window.__fuyuSmokeState = () => ({ firstFrameNotified });
    window.__fuyuInspectSlots = () => {
      const rootEl = document.getElementById("root");
      if (!rootEl) return { ready: false };
      const key = Object.keys(rootEl).find((k) => k.startsWith("__reactContainer$"));
      if (!key) return { ready: false };
      const containerFiber = rootEl[key];
      const rootFiber = containerFiber?.stateNode?.current ?? containerFiber;
      const registries = new Set();
      const mountedBySlot = {};
      const boundaryErrors = [];
      const isPlaceholder = (fn) => {
        if (!fn) return false;
        if (fn.fuyuLazyPlaceholder === true) return true;
        if (typeof fn === "function") {
          const src = Function.prototype.toString.call(fn);
          if ((src.includes('addEventListener("focus"') && src.includes('addEventListener("online"')) || (src.includes("addEventListener('focus'") && src.includes("addEventListener('online'"))) return true;
        }
        return false;
      };
      const stack = [rootFiber];
      const seen = new Set();
      while (stack.length > 0) {
        const fiber = stack.pop();
        if (!fiber || seen.has(fiber)) continue;
        seen.add(fiber);
        const props = fiber.memoizedProps;
        if (props && typeof props === "object") {
          if (props.registry && typeof props.registry.items === "function" && typeof props.registry.names === "function") registries.add(props.registry);
          if (typeof props.slot === "string" && props.item && typeof props.item.id === "string" && fiber.stateNode && typeof fiber.stateNode.componentDidCatch === "function") {
            const list = (mountedBySlot[props.slot] ??= []);
            list.push({ id: props.item.id, owner: props.item.owner, placeholder: isPlaceholder(props.item.component), errored: Boolean(fiber.memoizedState?.error) });
            if (fiber.memoizedState?.error) boundaryErrors.push(props.slot + ":" + props.item.id + ": " + String(fiber.memoizedState.error));
          }
        }
        if (fiber.sibling) stack.push(fiber.sibling);
        if (fiber.child) stack.push(fiber.child);
      }
      const registeredBySlot = {};
      for (const reg of registries) {
        for (const name of reg.names()) {
          const items = reg.items(name);
          if (items.length === 0 && registeredBySlot[name]) continue;
          registeredBySlot[name] = items.map((item) => ({ id: item.id, owner: item.owner, placeholder: isPlaceholder(item.component) }));
        }
      }
      const handleDotStatus = document.querySelector(".side-dock-handle__dot")?.getAttribute("data-status") ?? null;
      return { ready: rootEl.childElementCount > 0, crashed: Boolean(document.querySelector(".window-crash")), bodyText: document.body?.innerText ?? "", handleDotStatus, registeredBySlot, mountedBySlot, boundaryErrors };
    };
  })();`;
}
