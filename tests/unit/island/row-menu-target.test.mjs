import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const Fragment = Symbol("Fragment");
const RECT = { x: 100, y: 40, left: 100, top: 40, right: 140, bottom: 68, width: 40, height: 28 };

function createStrictDomEnv() {
  const win = new EventTarget();
  const doc = new EventTarget();
  const instances = new Set();
  const cache = new Map();
  let active = null;

  class NodeStub {
    constructor(tagName = "DIV") {
      this.tagName = tagName.toUpperCase();
      this.offsetWidth = 200;
      this.offsetHeight = 160;
      this.offsetTop = 0;
      this.clientWidth = 200;
      this.clientHeight = 160;
      this.scrollTop = 0;
      this.dataset = {};
      this.style = { getPropertyValue: () => "", setProperty() {}, removeProperty() {} };
      this.classList = { add() {}, remove() {}, toggle() {}, contains: () => false };
    }
    focus() {}
    blur() {}
    closest() { return null; }
    querySelector() { return null; }
    querySelectorAll() { return []; }
    getBoundingClientRect() { return RECT; }
    contains(other) {
      if (other !== null && !(other instanceof NodeStub)) {
        throw new TypeError("Argument 1 ('other') to Node.contains must be an instance of Node");
      }
      return other === this;
    }
  }

  class HTMLElementStub extends NodeStub {}

  Object.assign(win, {
    Event,
    document: doc,
    innerWidth: 1280,
    innerHeight: 900,
    getComputedStyle: () => ({ getPropertyValue: () => "" }),
  });
  Object.assign(doc, {
    body: new HTMLElementStub("BODY"),
    documentElement: new HTMLElementStub("HTML"),
    activeElement: null,
  });

  const iconProxy = new Proxy({}, { get: (_t, name) => (props) => ({ type: `Icon:${String(name)}`, props }) });
  const stubMod = new Proxy({}, { get: (_t, k) => (k === "__esModule" ? true : () => null) });

  function createInstance(renderFn) {
    const slots = [];
    let cursor = 0;
    let dirty = false;
    let lastProps;
    let tree = null;
    const flush = (kind) => slots.forEach((s) => {
      if (s?.kind === kind && s.pending) {
        s.pending = false;
        s.cleanup?.();
        s.cleanup = s.effect();
      }
    });
    const inst = {
      get tree() { return tree; },
      render(props = lastProps) {
        lastProps = props;
        for (let guard = 0; guard < 10; guard += 1) {
          dirty = false;
          cursor = 0;
          active = inst;
          tree = renderFn(lastProps);
          active = null;
          flush("layout");
          flush("passive");
          if (!dirty) break;
        }
        return tree;
      },
      rerender: () => inst.render(lastProps),
      unmount: () => slots.forEach((s) => {
        if (s?.cleanup) {
          s.cleanup();
          s.cleanup = undefined;
        }
      }),
      next: () => ({ slots, index: cursor++, markDirty: () => { dirty = true; } }),
    };
    return inst;
  }

  const hookEffect = (kind) => (effect, deps) => {
    const { slots, index } = active.next();
    const prev = slots[index];
    if (!prev || !deps || deps.some((d, i) => !Object.is(d, prev.deps?.[i]))) {
      slots[index] = { kind, deps, effect, cleanup: prev?.cleanup, pending: true };
    }
  };

  const react = {
    Fragment,
    useId: () => { const { slots, index } = active.next(); return (slots[index] ??= `id-${index}`); },
    useRef: (init) => { const { slots, index } = active.next(); return (slots[index] ??= { current: init }); },
    useState: (init) => {
      const owner = active;
      const { slots, index, markDirty } = owner.next();
      if (!(index in slots)) slots[index] = typeof init === "function" ? init() : init;
      return [slots[index], (next) => {
        const val = typeof next === "function" ? next(slots[index]) : next;
        if (!Object.is(val, slots[index])) {
          slots[index] = val;
          if (active === owner) markDirty();
          else if (!active) owner.rerender();
        }
      }];
    },
    useCallback: (fn) => fn,
    useMemo: (fn) => fn(),
    useLayoutEffect: hookEffect("layout"),
    useEffect: hookEffect("passive"),
  };

  const elements = new Map();
  const jsx = (type, props) => {
    if (typeof type === "string" && props?.ref) {
      const key = `${type}:${props.role ?? props.className ?? "el"}`;
      const el = elements.get(key) ?? new HTMLElementStub(type);
      elements.set(key, el);
      if (typeof props.ref === "function") props.ref(el);
      else props.ref.current = el;
    }
    return { type, props: props ?? {} };
  };

  const builtins = {
    react,
    "react-dom": { createPortal: (children, container) => ({ type: "Portal", props: { children, container } }) },
    "react/jsx-runtime": { Fragment, jsx, jsxs: jsx },
    "lucide-react": iconProxy,
  };

  function load(rel) {
    const resolved = [rel, `${rel}.ts`, `${rel}.tsx`, `${rel}/index.ts`, `${rel}/index.tsx`]
      .find((c) => existsSync(path.join(ROOT, c)) && statSync(path.join(ROOT, c)).isFile());
    if (!resolved) throw new Error(`Cannot resolve ${rel}`);
    if (cache.has(resolved)) return cache.get(resolved);
    const raw = readFileSync(path.join(ROOT, resolved), "utf8");
    const code = ts.transpileModule(raw, {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
    }).outputText;
    const exports = {};
    const module = { exports };
    const dir = path.posix.dirname(resolved);
    cache.set(resolved, exports);
    runInNewContext(code, {
      exports,
      module,
      window: win,
      document: doc,
      Event,
      Node: NodeStub,
      Element: HTMLElementStub,
      HTMLElement: HTMLElementStub,
      getComputedStyle: win.getComputedStyle,
      console,
      require: (spec) => {
        if (spec in builtins) return builtins[spec];
        if (/\.(css|svg|png|webp)$/.test(spec)) return stubMod;
        return spec.startsWith(".") ? load(path.posix.normalize(`${dir}/${spec}`)) : stubMod;
      },
    });
    return module.exports;
  }

  const mount = (Component, props) => {
    const inst = createInstance(Component);
    instances.add(inst);
    inst.render(props);
    return inst;
  };

  return { win, doc, elements, NodeStub, HTMLElementStub, load, mount, unmountAll: () => instances.forEach((i) => i.unmount()) };
}

function findNode(node, pred) {
  if (!node || typeof node !== "object") return null;
  if (Array.isArray(node)) {
    for (const item of node) {
      const hit = findNode(item, pred);
      if (hit) return hit;
    }
    return null;
  }
  return pred(node) ? node : findNode(node.props?.children, pred);
}

function dispatchWithTarget(emitter, type, target, extra = {}) {
  const event = new Event(type);
  Object.defineProperty(event, "target", { value: target, configurable: true });
  Object.assign(event, extra);
  emitter.dispatchEvent(event);
}

const CLICK = { button: 0, detail: 1, stopPropagation() {}, preventDefault() {} };

test("RowMenu closes on window blur and ignores non-Node targets without throwing WebKit Node.contains TypeError", () => {
  const env = createStrictDomEnv();
  const { RowMenu } = env.load("src/desktop/ui/components/list/RowMenu.tsx");
  const openChanges = [];
  const menu = env.mount(RowMenu, {
    label: "More",
    onOpenChange: (open) => openChanges.push(open),
    items: [{ key: "copy", label: "Copy", onSelect() {} }],
  });

  const openMenu = () => {
    findNode(menu.tree, (n) => n.type === "button").props.onClick(CLICK);
    assert.ok(findNode(menu.tree, (n) => n.props?.role === "menu"));
  };

  openMenu();
  env.win.dispatchEvent(new Event("blur"));
  assert.equal(findNode(menu.tree, (n) => n.props?.role === "menu"), null);
  assert.deepEqual(openChanges, [true, false]);

  openMenu();
  const menuEl = env.elements.get("div:menu");
  dispatchWithTarget(env.doc, "pointerdown", menuEl);
  assert.ok(findNode(menu.tree, (n) => n.props?.role === "menu"));

  dispatchWithTarget(env.doc, "keydown", env.win, { key: "Tab", preventDefault() {} });
  dispatchWithTarget(env.doc, "keydown", { notANode: true }, { key: "ArrowDown", preventDefault() {}, stopPropagation() {} });
  assert.ok(findNode(menu.tree, (n) => n.props?.role === "menu"));

  dispatchWithTarget(env.doc, "pointerdown", env.win);
  assert.equal(findNode(menu.tree, (n) => n.props?.role === "menu"), null);

  openMenu();
  dispatchWithTarget(env.doc, "scroll", env.win);
  assert.equal(findNode(menu.tree, (n) => n.props?.role === "menu"), null);

  env.unmountAll();
});

test("DisplayPopover handles non-Node targets on pointerdown, keydown, and window blur without throwing", () => {
  const env = createStrictDomEnv();
  const { DisplayPopover } = env.load("src/desktop/ui/components/list/DisplayPopover.tsx");
  const popover = env.mount(DisplayPopover, {
    label: "Display",
    rows: [{ key: "sort", title: "Sort", value: "recent", options: [{ value: "recent", label: "Recent" }], onSelect() {} }],
    renderTrigger: ({ ref, open, toggle }) => ({
      type: "button",
      props: {
        ref: (ref.current ??= env.doc.body),
        "aria-expanded": open,
        onClick: () => toggle(),
      },
    }),
  });

  const openPopover = () => {
    findNode(popover.tree, (n) => n.type === "button").props.onClick(CLICK);
    assert.ok(findNode(popover.tree, (n) => n.props?.role === "dialog"));
  };

  openPopover();
  dispatchWithTarget(env.win, "keydown", env.win, { key: "Tab", preventDefault() {} });
  assert.ok(findNode(popover.tree, (n) => n.props?.role === "dialog"));

  dispatchWithTarget(env.win, "pointerdown", env.win);
  assert.equal(findNode(popover.tree, (n) => n.props?.role === "dialog"), null);

  openPopover();
  env.win.dispatchEvent(new Event("blur"));
  assert.equal(findNode(popover.tree, (n) => n.props?.role === "dialog"), null);

  env.unmountAll();
});
