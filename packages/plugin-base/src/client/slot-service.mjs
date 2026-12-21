import { Component, Suspense, createContext, createElement, useContext, useId } from "react";
import { Service } from "cordis";
import { canDeclareSlotPoint } from "@fuyu/plugin-manifest/names";
import { BUILTIN, sanitizeSlotProps, SlotError } from "./slots.mjs";
import { useSlotItems } from "./react.mjs";
import { sealService } from "./seal-service.mjs";

const ORIGINAL = Symbol.for("cordis.original");
const SEAL_TOKEN = Symbol("fuyu.slot.seal");
const MEMO_TYPE = Symbol.for("react.memo");
const SealContext = createContext(null);
const SLOT_STATE = new WeakMap();

const RESERVED_ITEM_KEYS = new Set(["id", "order", "component", "view", "owner", "seq", "external", "replaces", "permissions"]);

function isPlainObject(value) {
  if (value === null || typeof value !== "object") return false;
  try {
    return !Array.isArray(value);
  } catch {
    return false;
  }
}

function cloneSafeJson(value, depth = 0) {
  if (depth > 8) return undefined;
  if (value === null || typeof value === "boolean" || typeof value === "string") return value;
  if (typeof value === "number") return Number.isFinite(value) ? value : undefined;
  try {
    if (Array.isArray(value)) {
      const arr = [];
      for (let i = 0; i < value.length; i += 1) {
        const cloned = cloneSafeJson(value[i], depth + 1);
        if (cloned !== undefined) arr.push(cloned);
      }
      return arr;
    }
    if (isPlainObject(value)) {
      const out = {};
      for (const [key, entry] of Object.entries(value)) {
        if (key === "__proto__" || key === "constructor" || key === "prototype") continue;
        const cloned = cloneSafeJson(entry, depth + 1);
        if (cloned !== undefined) out[key] = cloned;
      }
      return out;
    }
  } catch {
    return undefined;
  }
  return undefined;
}

function extractPublicMeta(item, metaSpec) {
  let allowedKeys = null;
  if (Array.isArray(metaSpec)) {
    allowedKeys = metaSpec;
  } else if (isPlainObject(metaSpec) && isPlainObject(metaSpec.properties)) {
    try {
      allowedKeys = Object.keys(metaSpec.properties);
    } catch {
      allowedKeys = [];
    }
  }
  let keys = allowedKeys;
  if (!keys) {
    try {
      keys = Object.keys(item).filter((key) => !RESERVED_ITEM_KEYS.has(key));
    } catch {
      keys = [];
    }
  }
  const out = {};
  for (const key of keys) {
    if (RESERVED_ITEM_KEYS.has(key) || key === "__proto__" || key === "constructor" || key === "prototype") continue;
    try {
      if (!Object.hasOwn(item, key)) continue;
      const safe = cloneSafeJson(item[key]);
      if (safe !== undefined) out[key] = safe;
    } catch {}
  }
  return Object.freeze(out);
}

function toPublicEntry(item, metaSpec) {
  return Object.freeze({
    id: item.id,
    plugin: item.owner,
    order: item.order,
    replaces: Object.freeze([...(item.replaces ?? [])]),
    meta: extractPublicMeta(item, metaSpec),
  });
}

function canOwnSlotPoint(owner, slotName, { official = false } = {}) {
  if (owner === BUILTIN) return true;
  if (typeof owner !== "string" || typeof slotName !== "string") return false;
  return canDeclareSlotPoint(owner, slotName, { official });
}

function renderDeclarativeView(view) {
  const title = typeof view.title === "string" ? view.title : "";
  const body = typeof view.value === "string" ? view.value : typeof view.description === "string" ? view.description : "";
  return createElement(
    "div",
    { "data-fuyu-view": typeof view.kind === "string" ? view.kind : "view" },
    title ? createElement("strong", null, title) : null,
    body ? createElement("span", null, body) : null,
  );
}

function isClassComponent(value) {
  return typeof value === "function" && Boolean(value.prototype && value.prototype.isReactComponent);
}

function invokeSealedComponent(component, frozenProps) {
  if (typeof component === "function") {
    if (isClassComponent(component)) return createElement(component, frozenProps);
    return component(frozenProps);
  }
  if (typeof component === "object" && component !== null) {
    if (component.$$typeof === MEMO_TYPE && typeof component.type === "function" && !isClassComponent(component.type)) {
      return component.type(frozenProps);
    }
    return createElement(component, frozenProps);
  }
  return null;
}

function createSealedElement(slotName, item, filteredProps, { fallback, onError } = {}) {
  const frozenProps = Object.freeze({ ...filteredProps });
  function SealedContribution() {
    if (useContext(SealContext) !== SEAL_TOKEN) {
      throw new SlotError("forbidden", "sealed slot contribution cannot be invoked directly");
    }
    const inner =
      typeof item.component === "function" || (typeof item.component === "object" && item.component !== null)
        ? invokeSealedComponent(item.component, frozenProps)
        : isPlainObject(item.view)
          ? renderDeclarativeView(item.view)
          : null;
    return createElement(
      "div",
      { className: "plugin-slot", "data-slot": slotName, "data-plugin": item.owner },
      createElement(Suspense, { fallback: null }, inner),
    );
  }

  class SealedSlotBoundary extends Component {
    constructor(props) {
      super(props);
      this.state = { error: null };
    }

    static getDerivedStateFromError(error) {
      return { error };
    }

    componentDidCatch(error) {
      onError?.({ slot: slotName, id: item.id, plugin: item.owner, error });
    }

    render() {
      if (this.state.error) {
        return typeof fallback === "function"
          ? fallback(this.state.error, Object.freeze({ id: item.id, plugin: item.owner }))
          : null;
      }
      return createElement(SealContext.Provider, { value: SEAL_TOKEN }, createElement(SealedContribution));
    }
  }

  function SealedSlotHost() {
    useId();
    return createElement(SealedSlotBoundary);
  }

  return Object.freeze(
    createElement(SealedSlotHost, {
      key: `${item.owner}:${item.id}:${item.seq}`,
    }),
  );
}

function stateOf(instance) {
  const raw = instance?.[ORIGINAL] ?? instance;
  const state = SLOT_STATE.get(raw);
  if (!state) throw new TypeError("invalid Slots service receiver");
  return state;
}

export class Slots extends Service {
  constructor(ctx, config) {
    super(ctx, "slots");
    const options = config && typeof config === "object" && "registry" in config;
    const rawSlotPoints = options && isPlainObject(config.slotPoints) ? config.slotPoints : null;
    const frozenSlotPoints = rawSlotPoints
      ? Object.freeze(
          Object.fromEntries(
            Object.entries(rawSlotPoints).map(([k, v]) => [k, isPlainObject(v) ? Object.freeze({ ...v }) : v]),
          ),
        )
      : null;
    SLOT_STATE.set(
      this,
      Object.freeze({
        registry: options ? config.registry : config,
        experimental: Object.freeze(options && Array.isArray(config.experimental) ? [...config.experimental] : []),
        permissions: Object.freeze(options && Array.isArray(config.permissions) ? [...config.permissions] : []),
        slotPoints: frozenSlotPoints,
        official: Boolean(options && config.official),
        onError: options && typeof config.onError === "function" ? config.onError : null,
      }),
    );
    sealService(this);
  }

  add(name, item) {
    const state = stateOf(this);
    const owner = this.ctx.fiber.name;
    return this.ctx.effect(
      () => state.registry.add(name, item, owner, { external: true, experimental: state.experimental, permissions: state.permissions }),
      `ctx.slots.add(${name})`,
    );
  }

  define(name, spec = {}) {
    const state = stateOf(this);
    if (spec !== undefined && !isPlainObject(spec)) {
      throw new SlotError("bad-rule", `ctx.slots.define(${String(name)}): spec must be an object`);
    }
    const owner = this.ctx.fiber.name;
    if (!canOwnSlotPoint(owner, name, { official: state.official })) {
      throw new SlotError("forbidden", `${owner} cannot define slot "${name}": third-party slot points must match <scope>.<slot>/v<N>`);
    }
    if (state.slotPoints !== null && !Object.hasOwn(state.slotPoints, name)) {
      throw new SlotError("forbidden", `${owner} cannot define slot "${name}": declare it in fuyu.slotPoints first`);
    }
    const declared = state.slotPoints?.[name] ?? null;
    const declaredProps = Array.isArray(declared?.props) ? declared.props : null;
    const specProps = Array.isArray(spec?.props) ? spec.props : null;
    const propsAllowlist = declaredProps
      ? (specProps ? declaredProps.filter((prop) => specProps.includes(prop)) : [...declaredProps])
      : (specProps ?? []);
    const mergedRule = {
      surface: declared?.surface ?? spec?.surface,
      kind: declared?.kind ?? spec?.kind ?? "list",
      perPlugin: declared?.perPlugin ?? spec?.perPlugin ?? 4,
      ...(declared?.max !== undefined || spec?.max !== undefined ? { max: declared?.max ?? spec?.max } : {}),
      ...(declared?.groupBy !== undefined || spec?.groupBy !== undefined ? { groupBy: declared?.groupBy ?? spec?.groupBy } : {}),
      accepts: declared?.accepts ?? spec?.accepts ?? ["view", "react"],
      ...(declared?.meta !== undefined || spec?.meta !== undefined ? { meta: declared?.meta ?? spec?.meta } : {}),
      props: propsAllowlist,
      permission: declared?.permission !== undefined ? declared.permission : (spec?.permission ?? null),
      keyByOwner: true,
      official: state.official,
      owner,
    };

    const registry = state.registry;
    let disposed = false;
    let undefine = null;
    const stopEffect = this.ctx.effect(() => {
      disposed = false;
      undefine = registry.define(name, mergedRule);
      return () => {
        disposed = true;
        undefine?.();
        undefine = null;
      };
    }, `ctx.slots.define(${name})`);

    const listEntries = (group) => registry.items(name, group).map((item) => toPublicEntry(item, mergedRule.meta));

    const selectItems = (items, { id, select } = {}) => {
      let current = id === undefined ? items : items.filter((item) => item.id === id);
      if (typeof select === "function") {
        const publicList = current.map((item) => toPublicEntry(item, mergedRule.meta));
        const picked = select(Object.freeze(publicList));
        if (Array.isArray(picked)) {
          const wanted = new Set(picked.map((entry) => `${entry?.plugin ?? ""}\0${entry?.id ?? ""}`));
          current = current.filter((item) => wanted.has(`${item.owner}\0${item.id}`));
        }
      }
      return current;
    };

    const renderList = (items, options = {}) => {
      const filteredProps = sanitizeSlotProps(options.props, propsAllowlist);
      return selectItems(items, options).map((item) =>
        createSealedElement(name, item, filteredProps, { fallback: options.fallback, onError: options.onError }),
      );
    };

    const DefinedSlotView = (viewProps = {}) => {
      const items = useSlotItems(registry, name, viewProps.group);
      return renderList(items, viewProps);
    };

    const callerCtx = this.ctx;
    return Object.freeze({
      get slot() {
        return name;
      },
      get owner() {
        return owner;
      },
      get active() {
        return !disposed && registry.rule(name)?.owner === owner;
      },
      list: (group) => Object.freeze(listEntries(group)),
      onChange: (listener) => {
        if (typeof listener !== "function") throw new TypeError(`slot "${name}" onChange requires a function`);
        return callerCtx.effect(
          () =>
            registry.subscribe((changed) => {
              if (changed !== name) return;
              try {
                listener(Object.freeze(listEntries()));
              } catch (error) {
                if (state.onError) state.onError(owner, name, error);
                else console.error(`[${owner}] slot "${name}" onChange listener failed`, error);
              }
            }),
          `ctx.slots.onChange(${name})`,
        );
      },
      render: (options = {}) => renderList(registry.items(name, options.group), options),
      Slot: DefinedSlotView,
      dispose: () => {
        disposed = true;
        undefine?.();
        undefine = null;
        return Promise.resolve(stopEffect()).then(() => {});
      },
    });
  }
}

Object.freeze(Slots.prototype);
