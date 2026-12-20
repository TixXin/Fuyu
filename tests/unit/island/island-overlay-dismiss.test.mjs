import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const Fragment = Symbol("Fragment");
const transpileCache = new Map();
const RECT = { x: 100, y: 40, left: 100, top: 40, right: 140, bottom: 68, width: 40, height: 28 };

function makeElementStub(tagName = "DIV", props = {}, hooks = {}) {
  let focused = false;
  const el = {
    tagName: tagName.toUpperCase(), props, offsetWidth: 200, offsetHeight: 160, offsetTop: 0, clientWidth: 200, clientHeight: 160,
    scrollTop: 0, isConnected: true, dataset: {}, style: { getPropertyValue: () => "", setProperty() {}, removeProperty() {} },
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    get isFocused() { return focused; }, focus() { focused = true; }, blur() { focused = false; }, scrollIntoView() {},
    contains: (node) => node === el || Boolean(hooks.contains?.(el, node)), closest: (sel) => hooks.closest?.(el, sel) ?? null,
    querySelector: () => null, querySelectorAll: () => [],
    getAnimations: () => [], getBoundingClientRect: () => hooks.rect?.(el) ?? RECT, addEventListener() {}, removeEventListener() {},
  };
  return el;
}

function createEnv(hooks = {}) {
  const win = new EventTarget(), doc = new EventTarget(), slotRegistry = new Map(), instances = new Set(), cache = new Map();
  let seq = 1, active = null;
  class ElementStub {}
  class SelectStub extends ElementStub {}
  const activeSelect = Object.assign(new SelectStub(), {
    tagName: "SELECT", blurred: false,
    closest: (sel) => (sel === "#island-panel" || sel === ".side-dock-drawer" ? { id: "island-panel" } : null),
    blur() { this.blurred = true; if (doc.activeElement === this) doc.activeElement = doc.body; },
  });

  Object.assign(win, {
    Event, document: doc, HTMLSelectElement: SelectStub, innerWidth: 1280, innerHeight: 900, devicePixelRatio: 1,
    setTimeout: () => seq++, clearTimeout() {}, setInterval: () => seq++, clearInterval() {}, requestAnimationFrame: () => seq++, cancelAnimationFrame() {},
    matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }), getSelection: () => null,
    getComputedStyle: () => ({ getPropertyValue: () => "", cursor: "default", backgroundImage: "none", backgroundColor: "transparent", display: "block" }),
  });
  Object.assign(doc, {
    body: makeElementStub("BODY"), documentElement: makeElementStub("HTML"), activeElement: null, hidden: false, visibilityState: "visible",
    getElementById: () => null, querySelector: () => null, querySelectorAll: () => [],
    createElement: () => ({ innerHTML: "", style: {}, setAttribute() {}, content: { querySelectorAll: () => [] } }),
  });

  const tProxy = () => new Proxy(() => "label", {
    get: (_t, k) => (k === Symbol.toPrimitive ? () => "label" : k === "localeTag" || k === "locale" ? "zh-CN" : tProxy()),
  });
  const iconProxy = new Proxy({}, { get: (_t, name) => (props) => ({ type: `Icon:${String(name)}`, props }) });
  const defineSlot = (id) => ({ add: (entry) => slotRegistry.set(id, [...(slotRegistry.get(id) ?? []), entry]) });
  const stubMod = new Proxy({}, { get: (_t, k) => (k === "__esModule" ? true : () => null) });

  function createInstance(renderFn) {
    const slots = [];
    let cursor = 0, dirty = false, lastProps, tree = null;
    const flush = (kind) => slots.forEach((s) => {
      if (s?.kind === kind && s.pending) { s.pending = false; s.cleanup?.(); s.cleanup = s.effect(); }
    });
    const inst = {
      get tree() { return tree; },
      render(props = lastProps) {
        lastProps = props;
        for (let guard = 0; guard < 10; guard += 1) {
          dirty = false; cursor = 0; active = inst; tree = renderFn(lastProps); active = null;
          flush("layout"); flush("passive");
          if (!dirty) break;
        }
        return tree;
      },
      rerender: () => inst.render(lastProps),
      unmount: () => slots.forEach((s) => { if (s?.cleanup) { s.cleanup(); s.cleanup = undefined; } }),
      next: () => ({ slots, index: cursor++, markDirty: () => { dirty = true; } }),
    };
    return inst;
  }

  const hookEffect = (kind) => (effect, deps) => {
    const { slots, index } = active.next(), prev = slots[index];
    if (!prev || !deps || deps.some((d, i) => !Object.is(d, prev.deps?.[i]))) {
      slots[index] = { kind, deps, effect, cleanup: prev?.cleanup, pending: true };
    }
  };
  const react = {
    Fragment, Component: class {},
    createContext: (val) => ({ _val: val, Provider: ({ children }) => children }),
    useContext: (ctx) => ctx._val,
    useId: () => { const { slots, index } = active.next(); return (slots[index] ??= `id-${index}`); },
    useRef: (init) => { const { slots, index } = active.next(); return (slots[index] ??= { current: init }); },
    useState: (init) => {
      const owner = active, { slots, index, markDirty } = owner.next();
      if (!(index in slots)) slots[index] = typeof init === "function" ? init() : init;
      return [slots[index], (next) => {
        const val = typeof next === "function" ? next(slots[index]) : next;
        if (!Object.is(val, slots[index])) {
          slots[index] = val;
          if (active === owner) markDirty(); else if (!active) owner.rerender();
        }
      }];
    },
    useCallback: (fn) => fn, useMemo: (fn) => fn(), useSyncExternalStore: (_s, get) => get(),
    forwardRef: (fn) => fn, memo: (fn) => fn, lazy: () => () => null,
    useLayoutEffect: hookEffect("layout"), useEffect: hookEffect("passive"),
  };

  const jsx = (type, props) => {
    if (typeof type === "string" && props?.ref) {
      const el = Object.setPrototypeOf(makeElementStub(type, props, hooks), ElementStub.prototype);
      if (typeof props.ref === "function") props.ref(el); else if (props.ref) props.ref.current = el;
    }
    return { type, props: props ?? {} };
  };
  const builtins = {
    react,
    "react-dom": { createPortal: (children, container) => ({ type: "Portal", props: { children, container } }) },
    "react/jsx-runtime": { Fragment, jsx, jsxs: jsx },
    "lucide-react": iconProxy,
    dompurify: { default: { addHook() {}, sanitize: (s) => s }, addHook() {}, sanitize: (s) => s },
  };

  function load(rel, mocks = {}) {
    const resolved = [rel, `${rel}.ts`, `${rel}.tsx`, `${rel}/index.ts`, `${rel}/index.tsx`]
      .find((c) => existsSync(path.join(ROOT, c)) && statSync(path.join(ROOT, c)).isFile());
    if (!resolved) throw new Error(`Cannot resolve ${rel}`);
    const key = `${resolved}::${Object.keys(mocks).sort().join(",")}`;
    if (cache.has(key)) return cache.get(key);
    let code = transpileCache.get(resolved);
    if (!code) {
      const raw = readFileSync(path.join(ROOT, resolved), "utf8").replaceAll("import.meta", "({ env: {}, hot: undefined, glob: () => ({}) })");
      code = ts.transpileModule(raw, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX } }).outputText;
      transpileCache.set(resolved, code);
    }
    const exports = {}, module = { exports }, dir = path.posix.dirname(resolved);
    cache.set(key, exports);
    runInNewContext(code, {
      exports, module, window: win, document: doc, Event,
      HTMLSelectElement: SelectStub, Element: ElementStub, HTMLElement: ElementStub, HTMLImageElement: ElementStub, Node: ElementStub,
      ResizeObserver: undefined, MutationObserver: undefined, navigator: { userAgent: "Mozilla/5.0", platform: "Win32" },
      localStorage: { getItem: () => null, setItem() {}, removeItem() {} }, performance: { now: () => 0 },
      requestAnimationFrame: win.requestAnimationFrame, cancelAnimationFrame: win.cancelAnimationFrame, getComputedStyle: win.getComputedStyle, console,
      require: (spec) => {
        if (spec in mocks) return mocks[spec];
        if (spec in builtins) return builtins[spec];
        if (spec.startsWith("@tauri-apps/") || /\.(css|svg|png|webp)$/.test(spec)) return stubMod;
        if (spec.endsWith("/i18n")) return { useTranslation: () => tProxy(), useLocale: () => ({ locale: "zh-CN" }), useErrorText: () => (e) => String(e) };
        if (spec.includes("plugin-kernel/slots")) return { defineSlot };
        if (spec.includes("plugin-kernel/useSlotEntries")) return { useSlotEntries: () => [] };
        if (spec.includes("plugin-kernel/services")) return { windowServices: { get: () => stubMod } };
        if (spec.includes("plugin-kernel/useIslandContributions")) {
          return { runIslandAction() {}, useIslandContributed: () => ({ status: null, preview: null, lines: [], hints: new Set(), popups: new Map(), glow: null, playback: false, summary: null }) };
        }
        if (spec.endsWith("/api") || spec.endsWith("/api.ts")) return new Proxy({}, { get: () => () => Promise.resolve(() => {}) });
        if (spec.startsWith(".") && spec.endsWith(".json")) {
          const data = JSON.parse(readFileSync(path.join(ROOT, path.posix.normalize(`${dir}/${spec}`)), "utf8"));
          return { __esModule: true, default: data };
        }
        return spec.startsWith(".") ? load(path.posix.normalize(`${dir}/${spec}`), mocks) : stubMod;
      },
    });
    return module.exports;
  }

  const mount = (Component, props) => { const inst = createInstance(Component); instances.add(inst); inst.render(props); return inst; };
  return { win, doc, ElementStub, activeSelect, slotRegistry, load, mount, unmountAll: () => instances.forEach((i) => i.unmount()) };
}

function findNode(node, pred) {
  if (!node || typeof node !== "object") return null;
  if (Array.isArray(node)) {
    for (const item of node) { const hit = findNode(item, pred); if (hit) return hit; }
    return null;
  }
  return pred(node) ? node : findNode(node.props?.children, pred);
}

const ev = { button: 0, detail: 1, clientX: 120, clientY: 80, target: null, stopPropagation() {}, preventDefault() {} };
const FEATURES = { todo: true, music: false, clipboard: false, shelf: false, qq: false, wechat: false, qqMail: false, agents: false, translation: false, calendar: false, screenshots: false, timer: false };
const noop = () => {};
const shellProps = (mode, part) => ({
  mode, part, page: "todo", appearanceMode: "classic", nativeGlassState: "disabled",
  isTucked: false, isDetached: true, showTitle: false, showCollapsedText: true, features: FEATURES,
  onOpenPage: noop, onWindowDragStart: noop, onCollapse: noop, onResetPosition: noop,
  minimizesToTray: true, onMinimize: noop, onOpenTranslator: null, onOpenSettings: noop,
  onTuck: noop, onReveal: noop, onPageChange: noop, pageDigitModifiers: "Alt",
  hoverSwitchPage: false, hoverSwitchDelayMs: 0, children: null,
});

test("collapsing IslandShell without pointerdown or blur closes open portal and inline menus/popovers", () => {
  const env = createEnv();
  const { IslandShell } = env.load("src/desktop/ui/windows/island/IslandShell.tsx");
  const { RowMenu } = env.load("src/desktop/ui/components/list/RowMenu.tsx");
  const { SelectControl } = env.load("src/desktop/ui/components/controls/SelectControl.tsx");
  const { TodoDatePicker } = env.load("src/desktop/ui/features/todos/TodoDatePicker.tsx");
  const { DisplayPopover } = env.load("src/desktop/ui/components/list/DisplayPopover.tsx");
  const { CityPicker } = env.load("src/desktop/ui/features/daily-widgets/CityPicker.tsx");
  env.load("src/desktop/ui/features/screenshot/plugin/island.tsx", {
    "./islandState": { screenshotIsland: { use: () => ({ startDelayed: noop, recording: null, delay: null, notice: null }) } },
  });
  const ScreenshotButton = env.slotRegistry.get("island.header/v1")?.find((e) => e.id === "screenshot")?.component;
  assert.ok(ScreenshotButton);

  const shell = env.mount(IslandShell, shellProps("expanded"));
  const rowChanges = [];
  const rowMenu = env.mount(RowMenu, { label: "More", onOpenChange: (o) => rowChanges.push(o), items: [{ key: "a", label: "A", onSelect: noop }] });
  const select = env.mount(SelectControl, { value: "a", options: [{ value: "a", label: "A" }], ariaLabel: "Dir", onChange: noop });
  const datePicker = env.mount(TodoDatePicker, { value: null, today: "2026-12-06", disabled: false, onChange: noop, labels: { today: "今", tomorrow: "明" } });
  const arrange = env.mount(DisplayPopover, { label: "Arrange", rows: [{ key: "sort", title: "Sort", value: "recent", options: [{ value: "recent", label: "Recent" }], onSelect: noop }], renderTrigger: ({ ref, open, toggle }) => ({ type: "button", props: { ref: (ref.current ??= env.doc.body), "aria-expanded": open, onClick: () => toggle() } }) });
  let cityClosed = 0;
  env.mount(CityPicker, { value: null, systemOption: true, onPick: noop, onClose: () => { cityClosed += 1; } });
  const shotBtn = env.mount(ScreenshotButton, {});

  findNode(rowMenu.tree, (n) => n.type === "button").props.onClick(ev);
  findNode(select.tree, (n) => n.type === "button").props.onClick();
  findNode(datePicker.tree, (n) => n.type === "button").props.onClick();
  findNode(arrange.tree, (n) => n.type === "button").props.onClick(ev);
  findNode(shotBtn.tree, (n) => n.type === "button").props.onContextMenu(ev);

  const menus = [
    [rowMenu, "menu", "RowMenu"], [select, "listbox", "SelectControl"], [datePicker, "dialog", "TodoDatePicker"],
    [arrange, "dialog", "DisplayPopover"], [shotBtn, "menu", "ScreenshotButton"],
  ];
  for (const [inst, role] of menus) assert.ok(findNode(inst.tree, (n) => n.props?.role === role));

  env.doc.activeElement = env.activeSelect;
  shell.render(shellProps("collapsed"));

  for (const [inst, role, name] of menus) {
    assert.equal(findNode(inst.tree, (n) => n.props?.role === role), null, `${name} closed on island collapse`);
  }
  assert.deepEqual(rowChanges, [true, false]);
  assert.equal(cityClosed, 1, "CityPicker invoked onClose on island collapse");
  assert.equal(env.activeSelect.blurred, true, "Focused native select inside #island-panel blurred on collapse");
  env.unmountAll();
});

test("TodoTagMenu popovers, NotchHeaderMore, and MailPanel link menu close on collapse while taskbar bar part stays inert", () => {
  const env = createEnv();
  const { IslandShell } = env.load("src/desktop/ui/windows/island/IslandShell.tsx");
  const { NotchHeaderMore } = env.load("src/desktop/ui/windows/island/NotchHeaderMore.tsx");
  const { TodoTagMenu } = env.load("src/desktop/ui/features/todos/island/TodoTagMenu.tsx");
  const { MailPanel } = env.load("src/desktop/ui/features/messages/mail/MailPanel.tsx");

  const shell = env.mount(IslandShell, shellProps("expanded", "panel"));
  const notchMore = env.mount(NotchHeaderMore, { items: [{ page: "todo", label: "Todo", icon: null, active: false }], page: "todo", isExpanded: true, onSelect: noop });
  findNode(notchMore.tree, (n) => n.type === "button").props.onClick(ev);
  assert.ok(findNode(notchMore.tree, (n) => n.props?.role === "menu"));

  const tagMenu = env.mount(TodoTagMenu, { todo: { title: "任务", recurrence: { kind: "daily" } }, today: "2026-12-06", onTag: noop });
  findNode(tagMenu.tree, (n) => typeof n.type === "function" && n.props?.groups).props.groups[0].items[0].onSelect();
  assert.ok(findNode(tagMenu.tree, (n) => n.props?.role === "dialog"));

  const mail = { id: "m1", uid: 1, sender: "GH", subject: "Build", receivedAt: 1000, unread: false };
  const mailPanel = env.mount(MailPanel, {
    navigation: null,
    controller: {
      snapshot: { revision: 1, email: "a@b.com", configured: true, enabled: true, syncing: false, status: "connected", unreadCount: 0, lastSyncedAt: 0, error: null, items: [mail] },
      mailboxes: [], busy: false, actionError: null, setEnabled: noop, refresh: noop, openMail: noop, selectMailbox: noop, markAllRead: noop,
      selectedMail: mail, content: { id: "m1", contentType: "text/html", content: '<p><a href="https://example.com">x</a></p>', attachments: [] },
      reading: false, readError: null, readMail: noop, closeReader: noop, openLink: noop, readerAccount: "a@b.com", markRead: noop,
      compose: null, startCompose: noop, startReply: noop, closeCompose: noop,
    },
  });
  const linkTarget = Object.assign(new env.ElementStub(), { closest: (s) => (s === "a[href]" ? { getAttribute: () => "https://example.com" } : null) });
  findNode(mailPanel.tree, (n) => n.props?.className === "qq-mail-body").props.onContextMenu({ ...ev, target: linkTarget });
  assert.ok(findNode(mailPanel.tree, (n) => n.props?.className === "qq-mail-link-menu"));

  const barOnly = env.mount(IslandShell, shellProps("collapsed", "bar"));
  barOnly.render(shellProps("collapsed", "bar"));
  assert.ok(findNode(tagMenu.tree, (n) => n.props?.role === "dialog"));

  shell.render(shellProps("collapsed", "panel"));
  assert.equal(findNode(notchMore.tree, (n) => n.props?.role === "menu"), null, "NotchHeaderMore menu closed on collapse");
  assert.equal(findNode(tagMenu.tree, (n) => n.props?.role === "dialog"), null, "TodoTagMenu popover closed on collapse");
  assert.equal(findNode(mailPanel.tree, (n) => n.props?.className === "qq-mail-link-menu"), null, "MailPanel link menu closed on collapse");
  env.unmountAll();
});

test("closing SideDock drawer dismisses open portal overlays", () => {
  const env = createEnv();
  const { useSideDockState } = env.load("src/desktop/ui/windows/side-dock/useSideDockState.ts");
  const { RowMenu } = env.load("src/desktop/ui/components/list/RowMenu.tsx");

  let dock = null;
  env.mount((p) => { dock = useSideDockState(p); return null; }, {
    edge: "left",
    sideDocks: {
      stages: 2, trigger: "hover", hoverDelayMs: 0, leaveDelayMs: 200, autoDrawer: "hover-item", gap: 8,
      stripStyle: "icon", density: "regular", headerStyle: "tabs", drawerWidth: 360, drawerHeight: 420, dragDropShelf: false,
      left: { enabled: true, along: 0.5, pinned: true, lastPage: "todo", pages: ["todo"] },
      right: { enabled: false, along: 0.5, pinned: false, lastPage: null, pages: [] },
    },
    saveSideDocks: noop, stripCount: 1, instantMotion: false,
  });
  assert.equal(dock.visualState, "drawer");

  const rowMenu = env.mount(RowMenu, { label: "DockMenu", items: [{ key: "1", label: "Pin", onSelect: noop }] });
  findNode(rowMenu.tree, (n) => n.type === "button").props.onClick(ev);
  assert.ok(findNode(rowMenu.tree, (n) => n.props?.role === "menu"));

  dock.dismiss();
  assert.equal(dock.drawerPhase, "closing");
  assert.equal(findNode(rowMenu.tree, (n) => n.props?.role === "menu"), null, "RowMenu dismissed when SideDock drawer begins closing");
  env.unmountAll();
});

test("dismissOverlays direct subscription and CollapsedMore hidden guard clean up cleanly", async () => {
  const { dismissIslandOverlays, subscribeIslandOverlayDismiss } = await import("../../../src/desktop/ui/lib/island-overlay/dismissOverlays.ts");
  const bus = new EventTarget();
  let calls = 0;
  const stop = subscribeIslandOverlayDismiss(() => { calls += 1; }, bus);
  dismissIslandOverlays(bus);
  assert.equal(calls, 1);
  stop();
  dismissIslandOverlays(bus);
  dismissIslandOverlays(null);
  assert.equal(calls, 1);

  const env = createEnv();
  const { CollapsedMore } = env.load("src/desktop/ui/windows/island/CollapsedMore.tsx");
  const { dismissIslandSurfaceOverlays, HIDE_TOOLTIP_EVENT } = await import("../../../src/desktop/ui/lib/island-overlay/dismissOverlays.ts");
  const more = env.mount(CollapsedMore, { rows: [{ id: "todo", name: "Todo", page: "todo" }], onOpenPage: noop, hidden: false });
  findNode(more.tree, (n) => n.type === "button").props.onClick(ev);
  assert.ok(findNode(more.tree, (n) => n.props?.role === "menu"));
  more.render({ rows: [{ id: "todo", name: "Todo", page: "todo" }], onOpenPage: noop, hidden: true });
  assert.equal(findNode(more.tree, (n) => n.props?.role === "menu"), null);

  more.render({ rows: [{ id: "todo", name: "Todo", page: "todo" }], onOpenPage: noop, hidden: false });
  findNode(more.tree, (n) => n.type === "button").props.onClick(ev);
  assert.ok(findNode(more.tree, (n) => n.props?.role === "menu"));
  let tooltipEvents = 0;
  let nativeClosed = 0;
  env.win.addEventListener(HIDE_TOOLTIP_EVENT, () => { tooltipEvents += 1; });
  dismissIslandSurfaceOverlays({ target: env.win, doc: env.doc, onNativeDismiss: () => { nativeClosed += 1; } });
  assert.equal(findNode(more.tree, (n) => n.props?.role === "menu"), null);
  assert.equal(tooltipEvents, 1);
  assert.equal(nativeClosed, 1);

  const { LauncherWidget } = env.load("src/desktop/ui/features/system-widgets/LauncherWidget.tsx");
  const launcher = env.mount(LauncherWidget, { width: 240, height: 120 });
  findNode(launcher.tree, (n) => n.props?.className === "sys-launcher__edit").props.onClick(ev);
  assert.equal(findNode(launcher.tree, (n) => n.props?.["data-editing"] === true)?.props?.["data-editing"], true);
  dismissIslandSurfaceOverlays({ target: env.win, doc: env.doc });
  assert.equal(findNode(launcher.tree, (n) => n.props?.["data-editing"] === true), null);

  const { useTodoDeleteConfirm } = env.load("src/desktop/ui/features/todos/useTodoDeleteConfirm.ts");
  let confirmState = null;
  env.mount(() => {
    confirmState = useTodoDeleteConfirm({
      pageMode: "today",
      todos: [{ id: "t1", title: "Task", completed: false, createdAt: 0 }],
      scheduledTodos: [],
      onDeleteTodo: noop,
      onDeleteScheduledTodo: noop,
      onClearDone: noop,
    });
    return null;
  }, {});
  confirmState.requestDeleteTodo("t1");
  assert.equal(confirmState.confirmTodoId, "t1");
  dismissIslandSurfaceOverlays({ target: env.win, doc: env.doc });
  assert.equal(confirmState.confirmTodoId, null);
  env.unmountAll();
});

test("ScreenshotButton delay menu portals to .stage and clamps within narrow and short island bounds", () => {
  const box = (left, top, width, height) => ({ x: left, y: top, left, top, right: left + width, bottom: top + height, width, height });
  let panelRect = box(360, 12, 560, 140), anchorRect = box(400, 22, 34, 26), panelLight = false;
  const stageEl = { tagName: "MAIN", closest: () => null }, panelEl = { tagName: "DIV", getBoundingClientRect: () => panelRect }, lightEl = { tagName: "DIV" };
  const capWidth = (el, natural) => Math.min(natural, Number.isFinite(el.props.style?.maxWidth) ? el.props.style.maxWidth : natural);
  const env = createEnv({
    rect: (el) => (el.props?.role === "menu" ? box(0, 0, capWidth(el, 132), 96) : anchorRect),
    closest: (_el, sel) => (sel === ".stage" ? stageEl : sel === ".island-light" ? (panelLight ? lightEl : null) : [".island__expanded", ".island__surface", ".island"].includes(sel) ? panelEl : null),
  });
  env.load("src/desktop/ui/features/screenshot/plugin/island.tsx", {
    "./islandState": { screenshotIsland: { use: () => ({ startDelayed: noop, recording: null, delay: null, notice: null }) } },
  });
  const ScreenshotButton = env.slotRegistry.get("island.header/v1")?.find((e) => e.id === "screenshot")?.component;
  const shot = env.mount(ScreenshotButton, {});
  const button = () => findNode(shot.tree, (n) => n.type === "button" && n.props?.["aria-haspopup"] === "menu");
  button().props.onContextMenu(ev);
  const shotPortal = findNode(shot.tree, (n) => n.type === "Portal");
  assert.ok(shotPortal && shotPortal.props.container === stageEl, "ScreenshotButton delay menu portals to .stage");
  let shotMenu = findNode(shotPortal, (n) => n.props?.role === "menu");
  assert.ok(shotMenu.props.style.left >= panelRect.left && shotMenu.props.style.left + 132 <= panelRect.right && shotMenu.props.style.maxHeight <= panelRect.bottom - shotMenu.props.style.top);
  env.win.dispatchEvent(Object.assign(new Event("keydown"), { key: "Escape" }));
  assert.equal(findNode(shot.tree, (n) => n.props?.role === "menu"), null, "Escape closes delay menu");

  panelRect = box(470, 12, 120, 240);
  anchorRect = box(550, 22, 34, 26);
  panelLight = true;
  button().props.onContextMenu(ev);
  shotMenu = findNode(shot.tree, (n) => n.props?.role === "menu");
  assert.ok(shotMenu.props.style.maxWidth <= 120 - 16 && shotMenu.props.style.left >= panelRect.left + 8, `narrow panel clamps delay menu: left=${shotMenu.props.style.left}`);
  assert.match(shotMenu.props.className, /\bisland-light\b/);
  env.unmountAll();
});
