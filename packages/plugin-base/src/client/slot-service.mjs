import { Service } from "cordis";
import { canDeclareSlotPoint } from "@fuyu/plugin-manifest/names";
import { BUILTIN, sanitizeSlotProps, SlotError } from "./slots.mjs";
import { useSlotItems } from "./react.mjs";
import { sealService } from "./seal-service.mjs";
import { createSealer, isPlainObject, toPublicEntry } from "./slot-seal.mjs";

const ORIGINAL = Symbol.for("cordis.original");
const SLOT_STATE = new WeakMap();

function canOwnSlotPoint(owner, slotName, { official = false } = {}) {
  if (owner === BUILTIN) return true;
  if (typeof owner !== "string" || typeof slotName !== "string") return false;
  return canDeclareSlotPoint(owner, slotName, { official });
}

function stateOf(instance) {
  const raw = instance?.[ORIGINAL] ?? instance;
  const state = SLOT_STATE.get(raw);
  if (!state) throw new TypeError("invalid Slots service receiver");
  return state;
}

const ownerOf = (state, instance) => state.owner ?? instance.ctx.fiber.name;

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
        owner: options && typeof config.owner === "string" && config.owner ? config.owner : null,
        onError: options && typeof config.onError === "function" ? config.onError : null,
        onReject: options && typeof config.onReject === "function" ? config.onReject : null,
      }),
    );
    sealService(this);
  }

  add(name, item) {
    const state = stateOf(this);
    const owner = ownerOf(state, this);
    const onReject = state.onReject ? (error, info) => state.onReject(owner, error, info) : null;
    return this.ctx.effect(
      () => state.registry.add(name, item, owner, { external: true, experimental: state.experimental, permissions: state.permissions, onReject }),
      `ctx.slots.add(${name})`,
    );
  }

  define(name, spec = {}) {
    const state = stateOf(this);
    if (spec !== undefined && !isPlainObject(spec)) {
      throw new SlotError("bad-rule", `ctx.slots.define(${String(name)}): spec must be an object`);
    }
    const owner = ownerOf(state, this);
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

    const seal = createSealer(name, propsAllowlist);
    const renderList = (items, options = {}) => {
      const filteredProps = sanitizeSlotProps(options.props, propsAllowlist);
      return selectItems(items, options).map((item) => seal(item, filteredProps, { fallback: options.fallback, onError: options.onError }));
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
