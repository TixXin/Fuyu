import type { Context } from "@fuyu/plugin-base";
import {
  fuyuWorldClockV1,
  type FuyuWorldClockCitiesResult,
  type FuyuWorldClockCity,
  type FuyuWorldClockFocusedResult,
} from "@fuyu/plugin-services";
import type { WorldCity, WorldClockSnapshot } from "./model.ts";

function toPublicCity(city: WorldCity): FuyuWorldClockCity {
  return {
    id: city.id,
    timeZone: city.timeZone,
    labelZh: city.labelZh,
    labelEn: city.labelEn,
    shortCode: city.shortCode,
    pinned: city.pinned,
    ...(city.name ? { name: city.name } : {}),
  };
}

function focusedCityOf(cities: readonly WorldCity[]): WorldCity | null {
  return cities.find((city) => city.pinned) ?? cities[0] ?? null;
}

export function buildWorldClockCities(snapshot: WorldClockSnapshot): FuyuWorldClockCitiesResult {
  const focused = focusedCityOf(snapshot.cities);
  return {
    cities: snapshot.cities.map(toPublicCity),
    focusedId: focused?.id ?? null,
    timeFormat: snapshot.settings.timeFormat,
    showSeconds: snapshot.settings.showSeconds,
    at: snapshot.at,
  };
}

export function buildWorldClockFocused(snapshot: WorldClockSnapshot): FuyuWorldClockFocusedResult {
  const focused = focusedCityOf(snapshot.cities);
  return {
    city: focused ? toPublicCity(focused) : null,
    total: snapshot.cities.length,
    timeFormat: snapshot.settings.timeFormat,
    showSeconds: snapshot.settings.showSeconds,
    at: snapshot.at,
  };
}

export function registerWorldClockService(
  ctx: Context,
  getSnapshot: () => WorldClockSnapshot,
): { notifyChanged: (snapshot: WorldClockSnapshot) => void } {
  const services = (ctx as unknown as { services?: { provide?: Context["services"]["provide"] } }).services;
  if (typeof services?.provide !== "function") {
    return { notifyChanged: () => {} };
  }
  const provider = services.provide(fuyuWorldClockV1, {
    cities: () => buildWorldClockCities(getSnapshot()),
    focused: () => buildWorldClockFocused(getSnapshot()),
  });
  return {
    notifyChanged(snapshot) {
      try {
        provider.emit("changed", buildWorldClockCities(snapshot));
      } catch {
        return;
      }
    },
  };
}
