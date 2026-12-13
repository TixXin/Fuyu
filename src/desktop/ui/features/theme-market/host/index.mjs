import { appearanceV1 } from "@fuyu/plugin-services";
import {
  appearanceEquals,
  appearanceFile,
  collectPluginThemes,
  parseMoodSubmission,
  readAppearance,
  reportedAppearance,
  writeAppearance,
} from "./appearance.mjs";

export const name = "theme-market";

export function apply(ctx) {
  const file = appearanceFile(ctx.dataDir);
  const logger = ctx.logger("theme-market");
  let current = readAppearance(file);
  const moods = new Map();

  const listThemes = () => collectPluginThemes(ctx.loader?.entries?.());
  let lastThemesKey = JSON.stringify(listThemes());

  const activeMoods = (now = Date.now()) => {
    let pruned = false;
    const list = [];
    for (const [id, entry] of moods) {
      if (entry.expiresAt !== null && entry.expiresAt <= now) {
        moods.delete(id);
        pruned = true;
        continue;
      }
      list.push({ ...entry });
    }
    if (pruned) provider.emit("moodChanged", { entries: list });
    return list;
  };

  const applyAppearance = (params) => {
    const next = reportedAppearance(current, params, { window: "island" }, Date.now());
    if (next === current) return current;
    const changed = !appearanceEquals(next, current);
    current = next;
    try {
      writeAppearance(file, current);
    } catch (error) {
      logger.warn(`could not save the island look to ${file}: ${error?.message ?? error}`);
    }
    if (changed) provider.emit("changed", current);
    return current;
  };

  const syncFromKernel = () => {
    if (typeof ctx?.rust?.call !== "function") return;
    void ctx.rust
      .call("appearance.current", {})
      .then((snapshot) => {
        if (snapshot && typeof snapshot === "object") applyAppearance(snapshot);
      })
      .catch(() => undefined);
  };

  const provider = ctx.services.provide(appearanceV1, {
    get: () => current,
    current: () => current,
    themes: () => listThemes(),
    report: (params, caller) => {
      const next = reportedAppearance(current, params, caller, Date.now());
      if (next === current) return current;
      const changed = !appearanceEquals(next, current);
      current = next;
      try {
        writeAppearance(file, current);
      } catch (error) {
        logger.warn(`could not save the island look to ${file}: ${error?.message ?? error}`);
      }
      if (changed) provider.emit("changed", current);
      return current;
    },
    setMood: (params, caller) => {
      const entry = parseMoodSubmission(params, caller, Date.now());
      moods.set(entry.id, entry);
      provider.emit("moodChanged", { entries: activeMoods(entry.updatedAt) });
      return { ...entry };
    },
    clearMood: (params, caller) => {
      const isAppWindow = Boolean(caller?.window && !caller.plugin);
      const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
      const source = typeof params?.source === "string" && params.source.trim() !== "" ? params.source.trim() : null;
      let cleared = false;
      for (const [id, entry] of [...moods.entries()]) {
        if (plugin) {
          if (entry.plugin === plugin && (!source || entry.source === source)) {
            moods.delete(id);
            cleared = true;
          }
        } else if (isAppWindow) {
          if (entry.plugin === null && (!source || entry.source === source)) {
            moods.delete(id);
            cleared = true;
          }
        }
      }
      if (cleared) provider.emit("moodChanged", { entries: activeMoods() });
      return { cleared };
    },
    moods: () => activeMoods(),
  });

  const syncPlugins = () => {
    const nextKey = JSON.stringify(listThemes());
    if (nextKey !== lastThemesKey) {
      lastThemesKey = nextKey;
      provider.emit("changed", current);
    }
    const entries = ctx.loader?.entries?.();
    if (!entries) return;
    const active = new Set();
    for (const entry of entries) {
      if (entry.options?.disabled !== true && entry.innerFiber?.state === 2 && typeof entry.options?.id === "string") {
        active.add(entry.options.id);
      }
    }
    let dropped = false;
    for (const [id, entry] of [...moods.entries()]) {
      if (entry.plugin && !active.has(entry.plugin)) {
        moods.delete(id);
        dropped = true;
      }
    }
    if (dropped) provider.emit("moodChanged", { entries: activeMoods() });
  };

  ctx.on("internal/status", syncPlugins);
  ctx.on("loader/partial-dispose", syncPlugins);
  syncFromKernel();
  if (typeof ctx?.rust?.on === "function") {
    const offSettings = ctx.rust.on("settings.changed", (payload) => {
      if (Array.isArray(payload?.keys) && payload.keys.includes("fuyu-settings")) syncFromKernel();
    });
    if (typeof ctx.effect === "function") ctx.effect(() => offSettings, "theme-market.appearance.sync");
  }
}
