import { Component, Suspense, createContext, createElement, useContext, useId } from "react";
import { SlotError } from "./slots.mjs";

const SEAL_TOKEN = Symbol("fuyu.slot.seal");
const MEMO_TYPE = Symbol.for("react.memo");
const SealContext = createContext(null);

const RESERVED_ITEM_KEYS = new Set(["id", "order", "component", "view", "owner", "seq", "external", "replaces", "permissions"]);

export function isPlainObject(value) {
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

export function toPublicEntry(item, metaSpec) {
  return Object.freeze({
    id: item.id,
    plugin: item.owner,
    order: item.order,
    replaces: Object.freeze([...(item.replaces ?? [])]),
    meta: extractPublicMeta(item, metaSpec),
  });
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

export function createSealedElement(slotName, item, filteredProps, { fallback, onError } = {}) {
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
