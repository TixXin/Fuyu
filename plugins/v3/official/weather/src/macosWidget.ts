import type { Context } from "@fuyu/plugin-base";
import { defineService } from "@fuyu/plugin-base/services";
import { conditionKind, conditionLabel, type ConditionKind } from "./conditions.ts";
import { currentLocale } from "./locale.ts";
import type { WeatherHour, WeatherState } from "./types.ts";

export const MACOS_WIDGET_CARD_ID = "now";
const MAX_TIMELINE_HOURS = 8;
const LOCAL_ISO_RE = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/;

const ICONS: Record<ConditionKind, string> = {
  clear: "sun",
  partly: "cloud-sun",
  cloudy: "cloud",
  fog: "cloud-fog",
  rain: "cloud-rain",
  snow: "snowflake",
  storm: "cloud-lightning",
};

const TONES: Partial<Record<ConditionKind, "neutral" | "accent" | "warning">> = {
  rain: "accent",
  storm: "warning",
  snow: "accent",
};

const macosWidgetsService = defineService("macos-widgets/v1", {
  methods: {
    setView: {},
    removeView: {},
    clear: {},
  },
  events: {},
});

interface TimeZoneContext {
  timezone?: string;
  utcOffsetSeconds?: number;
  longitude?: number;
}

function wallClockAsUtcMs(epochMs: number, timeZone: string): number | null {
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hourCycle: "h23",
    }).formatToParts(new Date(epochMs));
    const map: Record<string, number> = {};
    for (const part of parts) {
      if (part.type !== "literal") map[part.type] = Number(part.value);
    }
    const hour = map.hour === 24 ? 0 : map.hour;
    if (
      !Number.isFinite(map.year) ||
      !Number.isFinite(map.month) ||
      !Number.isFinite(map.day) ||
      !Number.isFinite(hour) ||
      !Number.isFinite(map.minute) ||
      !Number.isFinite(map.second)
    ) {
      return null;
    }
    return Date.UTC(map.year, map.month - 1, map.day, hour, map.minute, map.second);
  } catch {
    return null;
  }
}

export function parseHourEpochMs(rawTime: string, tz: TimeZoneContext, index: number, baseMs: number): number {
  const trimmed = rawTime.trim();
  if (/[Zz]$|[+-]\d{2}:?\d{2}$/.test(trimmed)) {
    const explicit = Date.parse(trimmed);
    if (Number.isFinite(explicit) && explicit > 0) return explicit;
  }
  const match = LOCAL_ISO_RE.exec(trimmed);
  if (match) {
    const asUtcMs = Date.UTC(
      Number(match[1]),
      Number(match[2]) - 1,
      Number(match[3]),
      Number(match[4]),
      Number(match[5]),
      Number(match[6] ?? "0"),
    );
    if (Number.isFinite(asUtcMs)) {
      if (tz.timezone) {
        const firstWall = wallClockAsUtcMs(asUtcMs, tz.timezone);
        if (firstWall !== null) {
          const candidate = asUtcMs - (firstWall - asUtcMs);
          const secondWall = wallClockAsUtcMs(candidate, tz.timezone);
          return secondWall !== null ? asUtcMs - (secondWall - candidate) : candidate;
        }
      }
      if (typeof tz.utcOffsetSeconds === "number" && Number.isFinite(tz.utcOffsetSeconds)) {
        return asUtcMs - Math.round(tz.utcOffsetSeconds * 1000);
      }
      if (typeof tz.longitude === "number" && Number.isFinite(tz.longitude)) {
        return asUtcMs - Math.round(tz.longitude / 15) * 3_600_000;
      }
      return asUtcMs;
    }
  }
  const fallbackParsed = Date.parse(trimmed);
  if (Number.isFinite(fallbackParsed) && fallbackParsed > 0) return fallbackParsed;
  return baseMs + (index + 1) * 3_600_000;
}

function buildHourMetric(hour: WeatherHour, place: string, unit: string, locale: "zh-CN" | "en") {
  const zh = locale === "zh-CN";
  const kind = conditionKind(hour.code);
  const label = conditionLabel(hour.code, locale);
  const popText = hour.pop >= 20 ? (zh ? ` · 降水 ${Math.round(hour.pop)}%` : ` · Rain ${Math.round(hour.pop)}%`) : "";
  return {
    type: "metric" as const,
    value: `${Math.round(hour.temp)}${unit}`,
    label: place || (zh ? "天气" : "Weather"),
    caption: `${label}${popText}`,
    icon: { name: ICONS[kind] },
    tone: TONES[kind] ?? "neutral",
  };
}

export function buildMacosWeatherView(state: WeatherState, locale = currentLocale(), nowMs = Date.now()) {
  const zh = locale === "zh-CN";
  const current = state.primaryForecast?.current ?? null;
  const place = state.primaryPlace?.name ?? "";
  const unit = state.config.units === "fahrenheit" ? "°F" : "°";
  const refreshAction = {
    id: "refresh",
    title: { "zh-CN": "刷新", en: "Refresh" },
    icon: { name: "refresh-cw" },
    primary: true,
    dispatch: { kind: "command" as const, command: "refresh" },
  };

  if (!current) {
    return {
      protocol: "fuyu-view/v1" as const,
      id: MACOS_WIDGET_CARD_ID,
      title: { "zh-CN": "天气", en: "Weather" },
      subtitle: { "zh-CN": "未设置城市", en: "No city configured" },
      block: {
        type: "metric" as const,
        value: "—",
        label: zh ? "还没有天气" : "No weather yet",
        caption: zh ? "在浮屿中添加一个城市" : "Add a city in Fuyu",
        icon: { name: "cloud" },
        tone: "neutral" as const,
      },
      actions: [refreshAction],
    };
  }

  const kind = conditionKind(current.code);
  const cond = conditionLabel(current.code, locale);
  const feels = zh ? `体感 ${Math.round(current.feels)}${unit}` : `Feels ${Math.round(current.feels)}${unit}`;
  const hourly = (state.primaryForecast?.hourly ?? []).slice(0, MAX_TIMELINE_HOURS);
  const tz: TimeZoneContext = {
    timezone: state.primaryPlace?.timezone ?? state.primaryForecast?.timezone,
    utcOffsetSeconds: state.primaryForecast?.utcOffsetSeconds,
    longitude: state.primaryPlace?.longitude,
  };
  const timeline = hourly.map((hour, index) => ({
    at: parseHourEpochMs(hour.time, tz, index, nowMs),
    title: hour.time.slice(-5),
    block: buildHourMetric(hour, place, unit, locale),
  }));

  return {
    protocol: "fuyu-view/v1" as const,
    id: MACOS_WIDGET_CARD_ID,
    title: place || (zh ? "天气" : "Weather"),
    subtitle: cond,
    staleAfterMs: Math.max(60_000, state.config.refreshMinutes * 60_000),
    block: {
      type: "metric" as const,
      value: `${Math.round(current.temp)}${unit}`,
      label: place || (zh ? "当前温度" : "Current"),
      caption: `${cond} · ${feels}`,
      icon: { name: ICONS[kind] },
      tone: TONES[kind] ?? "neutral",
    },
    ...(timeline.length > 0 ? { timeline } : {}),
    actions: [refreshAction],
  };
}

type MacosWidgetsClient = {
  setView(params: { cardId: string; view: Record<string, unknown> }): Promise<unknown>;
};

export function shareOnMacosWidget(
  ctx: Context,
  snapshot: () => WeatherState,
  platform: string = (globalThis as { process?: { platform?: string } }).process?.platform ?? "",
): (state: WeatherState) => void {
  if (platform !== "darwin") return () => undefined;
  let bridge: MacosWidgetsClient | null = null;
  let last = "";
  const push = (state: WeatherState) => {
    if (!bridge) return;
    const view = buildMacosWeatherView(state, currentLocale(), state.updatedAt || Date.now());
    const key = JSON.stringify(view);
    if (key === last) return;
    last = key;
    void bridge.setView({ cardId: MACOS_WIDGET_CARD_ID, view: view as unknown as Record<string, unknown> }).catch(() => {
      last = "";
    });
  };
  const seams = ctx as unknown as { inject?: Context["inject"] };
  if (typeof seams.inject !== "function") return () => undefined;
  seams.inject(["macos-widgets/v1"], (inner) => {
    bridge = inner.services.get(macosWidgetsService) as unknown as MacosWidgetsClient;
    last = "";
    push(snapshot());
    const lifecycle = inner as unknown as { effect?: (fn: () => () => void) => void };
    lifecycle.effect?.(() => () => {
      bridge = null;
    });
  });
  return push;
}
