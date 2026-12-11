import { commandsV1, marketV1, searchV1 } from "@fuyu/plugin-services";
import { COMMANDS_SOURCE, commandSource } from "./commandSource.mjs";
import { MARKET_SOURCE, marketSource } from "./marketSource.mjs";
import { createSearchRegistry } from "./registry.mjs";
import { openParamsOf, queryParamsOf, runParamsOf } from "./spec.mjs";

export const name = "search";
export const inject = { commands: null };

export const OPEN_COMMAND = "open";
export const openKeybindingFor = (platform) => (platform === "darwin" ? "Ctrl+Alt+Win+Space" : "Ctrl+Alt+Space");
export const OPEN_KEYBINDING = openKeybindingFor(process.platform);
const OPEN_TITLE = Object.freeze({ "zh-CN": "统一搜索", en: "Search everything" });
const ENTRY = Symbol.for("cordis.entry");

const ownerOf = (caller) => {
  const id = caller?.[ENTRY]?.options?.id;
  return typeof id === "string" && id ? id : null;
};

export function apply(ctx) {
  let provider = null;
  const registry = createSearchRegistry({
    schedule: (callback, ms) => ctx.setTimeout(callback, ms),
    onChange: () => provider?.emit("changed", {}),
    onResults: (payload) => provider?.emit("results", payload),
  });

  const stopAccessor = ctx.reflect.accessor("searchSources", {
    get() {
      const caller = this;
      return Object.freeze({
        register: (spec) => {
          const off = registry.register(spec, ownerOf(caller));
          caller.effect(() => off, `searchSources.register(${spec?.id ?? ""})`);
          return off;
        },
        changed: (id) => registry.changed(id),
      });
    },
  });
  ctx.effect(() => stopAccessor, "searchSources.accessor");
  ctx.provide(
    "search.sources",
    Object.freeze({
      register: (spec) => registry.register(spec),
      changed: (id) => registry.changed(id),
      sources: () => registry.sources(),
    }),
  );

  provider = ctx.services.provide(searchV1, {
    open: (params) => {
      provider?.emit("open", openParamsOf(params));
      return { opened: true };
    },
    sources: () => ({ sources: registry.sources() }),
    catalog: (params) => registry.catalog(params),
    query: (params) => registry.query(queryParamsOf(params)),
    run: (params) => registry.run(runParamsOf(params)),
  });
  ctx.effect(() => () => registry.cancel(), "search.cancel");

  const commands = ctx.services.get(commandsV1);
  ctx.effect(() => registry.register(commandSource(commands)), "search.commands");
  commands.on("changed", () => registry.changed(COMMANDS_SOURCE));

  let market = null;
  try {
    market = ctx.services.get(marketV1);
  } catch {
    market = null;
  }
  ctx.effect(() => registry.register(marketSource(market)), "search.market");
  market?.on("changed", () => registry.changed(MARKET_SOURCE));

  ctx.commands.register(OPEN_COMMAND, () => void provider?.emit("open", { query: "" }), { title: OPEN_TITLE, keybinding: OPEN_KEYBINDING });
}
