import { Component, Suspense, createElement } from "react";
import { Service } from "cordis";
import { ownsService, SERVICE_NAME } from "@fuyu/plugin-manifest/names";
import { BUILTIN, sanitizeSlotProps, SlotError } from "./slots.mjs";
import { useSlotItems } from "./react.mjs";

const LEGACY_GRANTS = Object.freeze({
  "desktop.widget/v1": Object.freeze(["@fuyu/base-desktop-widgets"]),
  "side-dock.action/v1": Object.freeze(["@fuyu/base-side-dock"]),
});

const RESERVED_ITEM_KEYS = new Set(["id", "order", "component", "view", "owner", "seq", "external", "replaces", "permissions"]);

function isPlainObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function cloneSafeJson(value, depth = 0) {
  if (depth > 8) return undefined;
  if (value === null || typeof value === "boolean" || typeof value === "string") return value;
  if (typeof value === "number") return Number.isFinite(value) ? value : undefined;
  if (Array.isArray(value)) {
    return value.map((item) => cloneSafeJson(item, depth + 1)).filter((item) => item !== undefined);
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
  return undefined;
}

function extractPublicMeta(item, metaSpec) {
  const allowedKeys = Array.isArray(metaSpec)
    ? metaSpec
    : isPlainObject(metaSpec) && isPlainObject(metaSpec.properties)
      ? Object.keys(metaSpec.properties)
      : null;
  const out = {};
  const keys = allowedKeys ?? Object.keys(item).filter((key) => !RESERVED_ITEM_KEYS.has(key));
  for (const key of keys) {
    if (RESERVED_ITEM_KEYS.has(key) || key === "__proto__" || key === "constructor" || key === "prototype") continue;
    if (!Object.hasOwn(item, key)) continue;
    const safe = cloneSafeJson(item[key]);
    if (safe !== undefined) out[key] = safe;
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

function canOwnSlotPoint(owner, slotName, { builtin = false, official = false } = {}) {
  if (builtin || owner === BUILTIN) return true;
  if (typeof owner !== "string" || typeof slotName !== "string" || !SERVICE_NAME.test(slotName)) return false;
  if (ownsService(owner, slotName)) return true;
  if (official && Array.isArray(LEGACY_GRANTS[slotName]) && LEGACY_GRANTS[slotName].includes(owner)) return true;
  return false;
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
    const { slot, id, plugin, onError } = this.props;
    onError?.({ slot, id, plugin, error });
  }

  render() {
    if (this.state.error) {
      return typeof this.props.fallback === "function"
        ? this.props.fallback(this.state.error, Object.freeze({ id: this.props.id, plugin: this.props.plugin }))
        : null;
    }
    return this.props.children;
  }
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

function createSealedElement(slotName, item, filteredProps, { fallback, onError } = {}) {
  function SealedContribution() {
    const inner = typeof item.component === "function" || (typeof item.component === "object" && item.component !== null)
      ? createElement(item.component, filteredProps)
      : isPlainObject(item.view)
        ? renderDeclarativeView(item.view)
        : null;
    return createElement(
      "div",
      { className: "plugin-slot", "data-slot": slotName, "data-plugin": item.owner },
      createElement(Suspense, { fallback: null }, inner),
    );
  }
  return createElement(
    SealedSlotBoundary,
    {
      key: `${item.owner}:${item.id}:${item.seq}`,
      slot: slotName,
      id: item.id,
      plugin: item.owner,
      fallback,
      onError,
    },
    createElement(SealedContribution),
  );
}

export class Slots extends Service {
  constructor(ctx, config) {
    super(ctx, "slots");
    const options = config && typeof config === "object" && "registry" in config;
    this.registry = options ? config.registry : config;
    this.experimental = options && Array.isArray(config.experimental) ? [...config.experimental] : [];
    this.permissions = options && Array.isArray(config.permissions) ? [...config.permissions] : [];
    this.slotPoints = options && isPlainObject(config.slotPoints) ? config.slotPoints : null;
    this.official = Boolean(options && config.official);
    this.builtin = Boolean(options && config.builtin);
  }

  add(name, item) {
    const owner = this.ctx.fiber.name;
    return this.ctx.effect(
      () => this.registry.add(name, item, owner, { external: !this.builtin, experimental: this.experimental, permissions: this.permissions }),
      `ctx.slots.add(${name})`,
    );
  }

  define(name, spec = {}) {
    if (spec !== undefined && !isPlainObject(spec)) {
      throw new SlotError("bad-rule", `ctx.slots.define(${String(name)}): spec must be an object`);
    }
    const owner = this.ctx.fiber.name;
    if (!canOwnSlotPoint(owner, name, { builtin: this.builtin, official: this.official })) {
      throw new SlotError("forbidden", `${owner} cannot define slot "${name}": third-party slot points must match <scope>.<slot>/v<N>`);
    }
    if (this.slotPoints !== null && !Object.hasOwn(this.slotPoints, name)) {
      throw new SlotError("forbidden", `${owner} cannot define slot "${name}": declare it in fuyu.slotPoints first`);
    }
    const declared = this.slotPoints?.[name] ?? null;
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
      owner,
    };

    const registry = this.registry;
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
          () => registry.subscribe((changed) => {
            if (changed === name) listener(Object.freeze(listEntries()));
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
