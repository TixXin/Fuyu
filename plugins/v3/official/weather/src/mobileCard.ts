import type { Context } from "@fuyu/plugin-base";
import { fuyuMobileV1, type MobileStatusCard, type MobileSurfaceCall } from "@fuyu/plugin-services";
import { conditionKind, conditionLabel, type ConditionKind } from "./conditions.ts";
import { currentLocale } from "./locale.ts";
import type { WeatherState } from "./types.ts";
import { buildWeatherCurrent } from "./weatherService.ts";

export const MOBILE_SURFACE = "now";

const ICONS: Record<ConditionKind, string> = { clear: "sun", partly: "cloud-sun", cloudy: "cloud", fog: "cloud-fog", rain: "cloud-rain", snow: "snowflake", storm: "cloud-lightning" };
const TONES: Partial<Record<ConditionKind, MobileStatusCard["tone"]>> = { rain: "accent", storm: "warning", snow: "accent" };

export function weatherCard(state: WeatherState): MobileStatusCard {
  const locale = currentLocale();
  const zh = locale === "zh-CN";
  const current = state.primaryForecast?.current ?? null;
  const place = state.primaryPlace?.name ?? "";
  if (!current) return { kind: "status", value: zh ? "还没有天气" : "No weather yet", caption: zh ? "在电脑上加一个城市" : "Add a city on the computer", icon: "cloud", tone: "neutral" };
  const unit = state.config.units === "fahrenheit" ? "°F" : "°";
  const kind = conditionKind(current.code);
  const temp = `${Math.round(current.temp)}${unit}`;
  const feels = zh ? `体感 ${Math.round(current.feels)}${unit}` : `feels ${Math.round(current.feels)}${unit}`;
  return {
    kind: "status",
    value: place ? `${place} ${temp}` : temp,
    caption: `${conditionLabel(current.code, locale)} · ${feels}`,
    icon: ICONS[kind],
    tone: TONES[kind] ?? "neutral",
  };
}

type Mobile = {
  register(params: { surface: string; card: MobileStatusCard }): Promise<unknown>;
  respond(params: { id: string; result?: unknown; error?: { code: string; message: string } }): Promise<unknown>;
  on(event: "call", listener: (call: MobileSurfaceCall) => void): () => unknown;
};

export function shareOnPhone(ctx: Context, snapshot: () => WeatherState): (state: WeatherState) => void {
  let mobile: Mobile | null = null;
  let last = "";
  const push = (state: WeatherState) => {
    if (!mobile) return;
    const card = weatherCard(state);
    const key = JSON.stringify(card);
    if (key === last) return;
    last = key;
    void mobile.register({ surface: MOBILE_SURFACE, card }).catch(() => {
      last = "";
    });
  };
  const seams = ctx as unknown as { inject?: Context["inject"] };
  if (typeof seams.inject !== "function") return () => undefined;
  seams.inject(["fuyu.mobile/v1"], (inner) => {
    mobile = inner.services.get(fuyuMobileV1) as unknown as Mobile;
    last = "";
    const client = mobile;
    client.on("call", (call) => {
      if (call.surface === MOBILE_SURFACE && call.method === "current") void client.respond({ id: call.id, result: { card: weatherCard(snapshot()), weather: buildWeatherCurrent(snapshot()) } }).catch(() => undefined);
      else void client.respond({ id: call.id, error: { code: "NOT_DECLARED", message: `no ${call.method} on ${call.surface}` } }).catch(() => undefined);
    });
    push(snapshot());
    const lifecycle = inner as unknown as { effect?: (fn: () => () => void) => void };
    lifecycle.effect?.(() => () => {
      mobile = null;
    });
  });
  return push;
}
