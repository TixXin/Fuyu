import { commandsV1, marketV1, searchV1 } from "@fuyu/plugin-services";
import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";
import { accessSubject, identityOf, requireOwnCommand, seamOwnerMayUse } from "./callerGate.mjs";
import { COMMANDS_SOURCE, commandSource } from "./commandSource.mjs";
import { MARKET_SOURCE, marketSource } from "./marketSource.mjs";
import { createSearchRegistry } from "./registry.mjs";
import { openParamsOf, queryParamsOf, runParamsOf, searchError, sourceOf } from "./spec.mjs";

export const name = "search";
export const inject = { commands: null, island: { required: false } };

export const OPEN_COMMAND = "open";
export const openKeybindingFor = (platform) => (platform === "darwin" ? "Ctrl+Alt+Win+Space" : "Ctrl+Alt+Space");
export const OPEN_KEYBINDING = openKeybindingFor(process.platform);
const OPEN_TITLE = Object.freeze({ "zh-CN": "统一搜索", en: "Search everything" });
const PENDING_OPEN_TTL_MS = 15_000;
const REV_CHANGE_COOLDOWN_MS = 250;
const ENTRY = Symbol.for("cordis.entry");

const ownerOf = (caller) => {
  const id = caller?.[ENTRY]?.options?.id;
  return typeof id === "string" && id ? id : null;
};

const searchIdOf = (entry) => (typeof entry?.data?.id === "string" && entry.data.id ? entry.data.id : entry.id);

export function apply(ctx) {
  let provider = null;
  const registry = createSearchRegistry({
    schedule: (callback, ms) => ctx.setTimeout(callback, ms),
    onChange: () => provider?.emit("changed", {}),
    onResults: (payload) => provider?.emit("results", payload),
  });

  const mirrored = new Map();

  const notifyMirroredChange = (record) => {
    if (!record.cooling) {
      record.cooling = true;
      record.dirty = false;
      registry.changed(record.sourceId);
      const step = () => {
        record.cancelTimer = null;
        if (record.disposed) return;
        if (record.dirty) {
          record.dirty = false;
          registry.changed(record.sourceId);
          record.cancelTimer = ctx.setTimeout(step, REV_CHANGE_COOLDOWN_MS);
        } else {
          record.cooling = false;
        }
      };
      record.cancelTimer = ctx.setTimeout(step, REV_CHANGE_COOLDOWN_MS);
      return;
    }
    record.dirty = true;
  };

  const syncEntries = (entries) => {
    const nextKeys = new Set();
    for (const entry of entries) {
      nextKeys.add(`${entry.plugin}:${entry.id}`);
    }
    for (const [key, record] of [...mirrored.entries()]) {
      if (!nextKeys.has(key)) {
        record.disposed = true;
        record.cancelTimer?.();
        record.cancelTimer = null;
        record.off();
        mirrored.delete(key);
      }
    }
    for (const entry of entries) {
      const key = `${entry.plugin}:${entry.id}`;
      const data = entry.data && typeof entry.data === "object" ? entry.data : {};
      const id = searchIdOf(entry);
      const rev = typeof data.rev === "number" ? data.rev : 0;
      const prev = mirrored.get(key);
      if (prev) {
        if (prev.rev !== rev) {
          prev.rev = rev;
          notifyMirroredChange(prev);
        }
        continue;
      }
      const label = data.label && typeof data.label === "object" ? data.label : { "zh-CN": id, en: id };
      const hasItems = data.hasItems === true;
      const hasSearch = data.hasSearch === true || (!hasItems && data.hasSearch !== false);
      const hasRun = data.hasRun === true;
      const access = data.hasAccess === true && entry.invoke ? (caller) => entry.invoke({ op: "access", caller }) : null;
      const proxySpec = {
        id,
        label,
        icon: data.icon,
        keyword: data.keyword,
        order: data.order ?? entry.order,
        minLength: data.minLength,
        timeoutMs: data.timeoutMs,
        cacheMs: data.cacheMs,
        ...(access ? { access } : {}),
        ...(hasItems && entry.invoke ? { items: ({ locale }) => entry.invoke({ op: "items", locale }) } : {}),
        ...(hasSearch && entry.invoke ? { search: ({ text, locale, id }, opts) => entry.invoke({ op: "search", text, locale, ...(id === undefined ? {} : { id }), signal: opts?.signal, limit: opts?.limit }) } : {}),
        ...(hasRun && entry.invoke ? { run: (raw, context) => entry.invoke({ op: "run", raw, locale: context?.locale, text: context?.text }) } : {}),
      };
      const owner = Object.hasOwn(data, "owner")
        ? data.owner
        : entry.plugin && entry.plugin !== "host" && entry.plugin !== "search"
          ? entry.plugin
          : null;
      try {
        const off = registry.register(proxySpec, owner);
        mirrored.set(key, { sourceId: id, off, rev, cooling: false, dirty: false, cancelTimer: null, disposed: false });
      } catch {}
    }
  };

  let nextOwnerOverride = undefined;

  const seam = defineBuiltinSeam(ctx, {
    point: "search.sources/v1",
    legacySeam: "search.sources",
    accessor: "searchSources",
    service: "search/v1",
    onChange: (entries) => syncEntries(entries),
    onHandoff: (event) => {
      if (event.active) syncEntries(seam.list());
    },
    toContribution: (rawSpec, caller, handle) => {
      const source = sourceOf(rawSpec);
      if (handle.list().some((entry) => searchIdOf(entry) === source.id)) {
        throw searchError("conflict", `the search source ${source.id} is already registered`);
      }
      const owner = nextOwnerOverride !== undefined ? nextOwnerOverride : ownerOf(caller);
      return {
        id: source.id,
        order: source.order,
        data: {
          id: source.id,
          label: source.label,
          icon: source.icon,
          keyword: source.keyword,
          order: source.order,
          minLength: source.minLength,
          timeoutMs: source.timeoutMs,
          cacheMs: source.cacheMs,
          hasItems: Boolean(source.items),
          hasSearch: Boolean(source.search),
          hasRun: Boolean(source.run),
          ...(source.access ? { hasAccess: true } : {}),
          owner,
        },
        handler: async (payload, meta) => {
          if (payload?.op === "access") return void (await source.access?.(accessSubject(payload.caller, meta?.caller)));
          if (!(await seamOwnerMayUse(source, meta?.caller))) return payload?.op === "run" ? null : [];
          if (payload?.op === "items") return source.items ? await source.items({ locale: payload.locale }) : [];
          if (payload?.op === "search") {
            return source.search
              ? await source.search({ text: payload.text, locale: payload.locale, ...(payload.id === undefined ? {} : { id: payload.id }) }, { signal: payload.signal, limit: payload.limit })
              : [];
          }
          if (payload?.op === "run") {
            return source.run ? await source.run(payload.raw, { locale: payload.locale, text: payload.text }) : null;
          }
          if (source.search) return await source.search({ text: payload?.text ?? "", locale: payload?.locale ?? "zh-CN" }, { signal: payload?.signal, limit: payload?.limit ?? 20 });
          if (source.items) return await source.items({ locale: payload?.locale ?? "zh-CN" });
          return [];
        },
      };
    },
    legacyMethods: () => ({
      changed: (id) => registry.changed(id),
      sources: () => registry.sources(),
    }),
  });

  syncEntries(seam.list());

  const registerBuiltinSource = (spec) => {
    nextOwnerOverride = null;
    try {
      return seam.register(spec, ctx);
    } finally {
      nextOwnerOverride = undefined;
    }
  };

  let pendingIslandOpen = null;

  const isIslandListening = () => Boolean(ctx.island?.isListening?.(searchV1.name, "open"));

  const flushPendingIslandOpen = () => {
    if (!pendingIslandOpen || !isIslandListening()) return;
    const pending = pendingIslandOpen;
    pendingIslandOpen = null;
    if (Date.now() - pending.at > PENDING_OPEN_TTL_MS) return;
    provider?.emit("open", { query: pending.query, summoned: true });
  };

  const openSearch = (params) => {
    const next = openParamsOf(params);
    if (isIslandListening()) {
      pendingIslandOpen = null;
      provider?.emit("open", next);
      return { opened: true };
    }
    provider?.emit("open", next);
    pendingIslandOpen = { query: next.query, at: Date.now() };
    void ctx.island?.openBuiltin?.("search")?.catch(() => null);
    return { opened: true };
  };

  provider = ctx.services.provide(searchV1, {
    open: openSearch,
    sources: () => ({ sources: registry.sources() }),
    catalog: (params, caller) => registry.catalog(params, identityOf(caller)),
    query: (params) => registry.query(queryParamsOf(params)),
    run: async (params, caller) => {
      const wanted = runParamsOf(params);
      requireOwnCommand(ctx, caller, wanted);
      return registry.run(wanted, identityOf(caller));
    },
  });
  provider.onInterest(() => flushPendingIslandOpen());
  ctx.effect(() => () => {
    registry.cancel();
    for (const record of mirrored.values()) {
      record.disposed = true;
      record.cancelTimer?.();
      record.cancelTimer = null;
      record.off();
    }
    mirrored.clear();
  }, "search.cancel");

  const commands = ctx.services.get(commandsV1);
  ctx.effect(() => registerBuiltinSource(commandSource(commands)), "search.commands");
  commands.on("changed", () => registry.changed(COMMANDS_SOURCE));

  let market = null;
  try {
    market = ctx.services.get(marketV1);
  } catch {
    market = null;
  }
  ctx.effect(() => registerBuiltinSource(marketSource(market)), "search.market");
  market?.on("changed", () => registry.changed(MARKET_SOURCE));

  ctx.commands.register(OPEN_COMMAND, () => void openSearch({ query: "" }), { title: OPEN_TITLE, keybinding: OPEN_KEYBINDING });
}
