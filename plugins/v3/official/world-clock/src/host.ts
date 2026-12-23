import { randomUUID } from "node:crypto";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { openOwnFile, storedObject, type LoadedFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { bindLocale, currentLocale } from "./locale.ts";
import {
  MAX_CITIES,
  METHODS,
  TOPICS,
  deriveNames,
  focusCity,
  isValidTimeZone,
  moveCity,
  normalizeSettings,
  normalizeStored,
  renameCity,
  type StoredWorldClock,
  type WorldClockSettings,
  type WorldClockSnapshot,
} from "./model.ts";
import { registerWorldClockService } from "./worldClockService.ts";

export const name = "@fuyu/world-clock";
export const inject = ["clients"];

type AddParams = { timeZone?: string; labelZh?: string; labelEn?: string; shortCode?: string };

function text(value: unknown, max: number): string {
  return typeof value === "string" ? value.trim().slice(0, max) : "";
}

function storedOf({ value, fresh }: LoadedFile<StoredWorldClock>): StoredWorldClock {
  return value ?? normalizeStored(fresh ? null : { cities: [] });
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const file = openOwnFile<StoredWorldClock>(join(ctx.dataDir, "world-clock.json"), {
    parse: (raw) => normalizeStored(storedObject(raw, "cities")),
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    back: (loaded) => {
      stored = storedOf(loaded);
      publish();
    },
  });
  let stored = storedOf(file.load());
  const edit = file.editing(ctx.clients);

  function settings(): WorldClockSettings {
    const { cities: _cities, ...rest } = stored;
    return rest;
  }

  function snapshot(): WorldClockSnapshot {
    return { cities: stored.cities, settings: settings(), at: Date.now() };
  }

  const worldClockService = registerWorldClockService(ctx, snapshot);

  function commit(nextStored: typeof stored): WorldClockSnapshot {
    file.save(nextStored);
    stored = nextStored;
    return publish();
  }

  function publish(): WorldClockSnapshot {
    const next = snapshot();
    ctx.clients.publish(TOPICS.snapshot, next);
    worldClockService.notifyChanged(next);
    return next;
  }

  const idOf = (params: unknown) => {
    const id = (params as { id?: unknown } | undefined)?.id;
    return typeof id === "string" ? id : "";
  };

  ctx.clients.handle(METHODS.snapshot, () => snapshot());

  edit(METHODS.add, (params?: AddParams) => {
    const timeZone = text(params?.timeZone, 64);
    if (!isValidTimeZone(timeZone)) throw new Error(`Invalid timeZone: ${timeZone}`);
    const derived = deriveNames(timeZone);
    const labelZh = text(params?.labelZh, 24) || derived.labelZh;
    const labelEn = text(params?.labelEn, 24) || derived.labelEn;
    const shortCode = text(params?.shortCode, 4).toUpperCase() || derived.shortCode;
    if (stored.cities.some((city) => city.timeZone === timeZone && city.labelEn === labelEn)) return snapshot();
    if (stored.cities.length >= MAX_CITIES) throw new Error(`At most ${MAX_CITIES} cities`);
    return commit({
      ...stored,
      cities: [
        ...stored.cities,
        { id: randomUUID(), timeZone, labelZh, labelEn, shortCode, pinned: stored.cities.length === 0 },
      ],
    });
  });

  edit(METHODS.remove, (params?: { id?: string }) => {
    const id = idOf(params);
    return commit({ ...stored, cities: stored.cities.filter((city) => city.id !== id) });
  });

  edit(METHODS.focus, (params?: { id?: string }) =>
    commit({ ...stored, cities: focusCity(stored.cities, idOf(params)) }),
  );

  edit(METHODS.move, (params?: { id?: string; to?: number }) =>
    commit({ ...stored, cities: moveCity(stored.cities, idOf(params), Number(params?.to)) }),
  );

  edit(METHODS.rename, (params?: { id?: string; name?: string }) =>
    commit({ ...stored, cities: renameCity(stored.cities, idOf(params), params?.name) }),
  );

  edit(METHODS.setSettings, (params?: Partial<WorldClockSettings>) =>
    commit({ ...normalizeSettings(params, settings()), cities: stored.cities }),
  );
}
