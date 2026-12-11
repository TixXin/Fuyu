import { Entry } from "@cordisjs/loader";

const ENTRY = Symbol.for("cordis.entry");

export function fiberEntry(fiber) {
  if (!fiber || Entry.isOuter(fiber)) return null;
  return fiber.parent?.[ENTRY] ?? null;
}

export function entryOf(ctx) {
  let current = ctx?.fiber;
  while (current) {
    const entry = fiberEntry(current);
    if (entry) return entry;
    const next = current.parent?.fiber;
    if (!next || next === current) return null;
    current = next;
  }
  return null;
}

export function ownerOf(fiber) {
  return entryOf({ fiber })?.options.id ?? null;
}

export function ownerOrHost(plugin) {
  if (typeof plugin !== "string" || !plugin) throw new TypeError("an event aimed at one plugin needs that plugin's id");
  return (ctx) => {
    const entry = entryOf(ctx);
    return !entry || entry.options.id === plugin;
  };
}

export function installInjectableAccessor(ctx, name, get) {
  const unprovide = ctx.provide(name, true);
  ctx.reflect.props[name] = { type: "accessor", get };
  const cleanup = ctx.effect(() => () => {
    delete ctx.reflect.props[name];
  }, `accessor(${name})`);
  return () => Promise.all([cleanup(), unprovide()]);
}
