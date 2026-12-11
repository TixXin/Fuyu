import type { Context } from "@fuyu/plugin-base";
import { fuyuMobileV1, type MobileCard, type MobileSurfaceDeclaration } from "@fuyu/plugin-services";
import { surfaceError, type ExternalCall, type SurfaceHub } from "./surfaces.ts";

export const CALL_TIMEOUT_MS = 15_000;

type Caller = { plugin?: string; window?: string };
type Params = Record<string, unknown>;
type Emit = (event: "call", data: ExternalCall, plugin: string) => boolean;

const SURFACE_ID = /^[a-z][a-z0-9-]{0,31}$/;
const ICON = /^[a-z][a-z0-9-]{0,31}$/;
const STALE_MIN_MS = 10_000;
const STALE_MAX_MS = 86_400_000;
const TONES = ["neutral", "accent", "success", "warning", "danger"];

function serviceError(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

function record(value: unknown, what: string): Params {
  if (!value || typeof value !== "object" || Array.isArray(value)) throw serviceError("bad-params", `${what} must be an object`);
  return value as Params;
}

function words(value: unknown, max: number, what: string, optional = false): string | undefined {
  if (value === undefined && optional) return undefined;
  if (typeof value !== "string" || value.length === 0) throw serviceError("bad-params", `${what} must be non-empty text`);
  return value.slice(0, max);
}

function pluginOf(caller: Caller): string {
  if (typeof caller?.plugin !== "string" || !caller.plugin || caller.window) throw serviceError("forbidden", "fuyu.mobile/v1 is for the host part of a plugin");
  return caller.plugin;
}

function methodOf(value: unknown, declared: MobileSurfaceDeclaration, what: string): string {
  const method = words(value, 32, what) as string;
  if (!declared.methods.includes(method)) throw serviceError("bad-params", `${what} ${method} is not declared for surface ${declared.id}`);
  return method;
}

function optional<T extends Params>(entries: [string, unknown][]): T {
  return Object.fromEntries(entries.filter(([, value]) => value !== undefined)) as T;
}

function staleAfter(value: unknown): number | undefined {
  if (value === undefined) return undefined;
  if (typeof value !== "number" || !Number.isFinite(value)) throw serviceError("bad-params", "card.staleAfterMs must be a number of milliseconds");
  return Math.min(STALE_MAX_MS, Math.max(STALE_MIN_MS, Math.round(value)));
}

export function normalizeCard(value: unknown, declared: MobileSurfaceDeclaration): MobileCard | null {
  if (value === undefined || value === null) return null;
  const card = record(value, "card");
  const staleAfterMs = staleAfter(card.staleAfterMs);
  const built = buildCard(card, declared);
  return staleAfterMs === undefined ? built : { ...built, staleAfterMs };
}

function buildCard(card: Params, declared: MobileSurfaceDeclaration): MobileCard {
  const title = words(card.title, 80, "card.title", true);
  if (card.kind === "status") {
    const tone = card.tone === undefined ? undefined : TONES.includes(card.tone as string) ? (card.tone as string) : null;
    if (tone === null) throw serviceError("bad-params", `card.tone must be one of ${TONES.join(", ")}`);
    const icon = card.icon === undefined ? undefined : typeof card.icon === "string" && ICON.test(card.icon) ? card.icon : null;
    if (icon === null) throw serviceError("bad-params", "card.icon must be an icon name like cloud-sun");
    return optional<MobileCard>([["kind", "status"], ["title", title], ["value", words(card.value, 80, "card.value")], ["caption", words(card.caption, 160, "card.caption", true)], ["icon", icon], ["tone", tone]]);
  }
  if (card.kind === "list") {
    if (!Array.isArray(card.items) || card.items.length > 50) throw serviceError("bad-params", "card.items must list at most 50 items");
    const items = card.items.map((raw, index) => {
      const item = record(raw, `card.items[${index}]`);
      const action = item.action === undefined ? undefined : record(item.action, `card.items[${index}].action`);
      const icon = item.icon === undefined ? undefined : typeof item.icon === "string" && ICON.test(item.icon) ? item.icon : null;
      if (icon === null) throw serviceError("bad-params", `card.items[${index}].icon must be an icon name like cloud-sun`);
      return optional([
        ["id", words(item.id, 64, `card.items[${index}].id`)],
        ["title", words(item.title, 120, `card.items[${index}].title`)],
        ["caption", words(item.caption, 160, `card.items[${index}].caption`, true)],
        ["icon", icon],
        ["action", action && { method: methodOf(action.method, declared, `card.items[${index}].action.method`), label: words(action.label, 24, `card.items[${index}].action.label`) }],
      ]);
    });
    return optional<MobileCard>([["kind", "list"], ["title", title], ["items", items]]);
  }
  if (card.kind === "controls") {
    if (!Array.isArray(card.controls) || card.controls.length === 0 || card.controls.length > 12) throw serviceError("bad-params", "card.controls must list 1-12 controls");
    const controls = card.controls.map((raw, index) => {
      const control = record(raw, `card.controls[${index}]`);
      const at = `card.controls[${index}]`;
      const base = { id: words(control.id, 64, `${at}.id`), label: words(control.label, 40, `${at}.label`), method: methodOf(control.method, declared, `${at}.method`) };
      if (control.kind === "button") return { kind: "button", ...base };
      if (control.kind === "toggle") return { kind: "toggle", ...base, value: control.value === true };
      if (control.kind === "slider") {
        const numbers = [control.value, control.min, control.max].map(Number);
        if (numbers.some((number) => !Number.isFinite(number)) || numbers[1] >= numbers[2]) throw serviceError("bad-params", `${at} needs numbers value, min < max`);
        const step = control.step === undefined ? undefined : Number(control.step);
        if (step !== undefined && !(step > 0)) throw serviceError("bad-params", `${at}.step must be above 0`);
        return optional([["kind", "slider"], ["id", base.id], ["label", base.label], ["method", base.method], ["value", numbers[0]], ["min", numbers[1]], ["max", numbers[2]], ["step", step]]);
      }
      throw serviceError("bad-params", `${at}.kind must be button, toggle or slider`);
    });
    return optional<MobileCard>([["kind", "controls"], ["title", title], ["controls", controls]]);
  }
  throw serviceError("bad-params", "card.kind must be status, list or controls");
}

export function provideFuyuMobile(ctx: Context, hub: SurfaceHub): void {
  const pending = new Map<string, { plugin: string; resolve(value: unknown): void; reject(error: Error): void; stop: () => unknown }>();
  let next = 0;

  const declaredSurface = async (plugin: string, surface: unknown): Promise<MobileSurfaceDeclaration> => {
    const id = words(surface, 32, "surface") as string;
    if (!SURFACE_ID.test(id)) throw serviceError("bad-params", "surface must be a declared surface id");
    const declared = (await hub.declared(plugin))?.surfaces.find((item) => item.id === id);
    if (!declared) throw serviceError("not-declared", `${plugin} declares no fuyu.mobile surface ${id}`);
    return declared;
  };

  const provider = ctx.services.provide(fuyuMobileV1, {
    async register(params, caller) {
      const plugin = pluginOf(caller);
      const input = record(params, "register params");
      const declared = await declaredSurface(plugin, input.surface);
      if (declared.view) throw serviceError("bad-params", `surface ${declared.id} is drawn from its view command ${declared.view}; it takes no card`);
      hub.register(plugin, declared, normalizeCard(input.card, declared));
      return { registered: true as const };
    },
    unregister(params, caller) {
      const plugin = pluginOf(caller);
      return { removed: hub.unregister(plugin, words(record(params, "unregister params").surface, 32, "surface") as string) };
    },
    respond(params, caller) {
      const plugin = pluginOf(caller);
      const input = record(params, "respond params");
      const entry = pending.get(words(input.id, 64, "id") as string);
      if (!entry || entry.plugin !== plugin) throw serviceError("not-found", "no phone call with that id is waiting for this plugin");
      pending.delete(input.id as string);
      void entry.stop();
      if (input.error !== undefined) {
        const failure = record(input.error, "error");
        const code = typeof failure.code === "string" && /^[A-Za-z_-]{1,32}$/.test(failure.code) ? failure.code : "PLUGIN_FAILED";
        entry.reject(surfaceError(code, words(failure.message, 512, "error.message") as string));
      } else entry.resolve(input.result ?? null);
      return { ok: true as const };
    },
    async publish(params, caller) {
      const plugin = pluginOf(caller);
      const input = record(params, "publish params");
      const declared = await declaredSurface(plugin, input.surface);
      const event = words(input.event, 32, "event") as string;
      if (!(declared.events ?? []).includes(event)) throw serviceError("bad-params", `event ${event} is not declared for surface ${declared.id}`);
      return { delivered: await hub.publish(plugin, declared.id, event, input.data) };
    },
  });
  const emit = provider.emit as unknown as Emit;

  hub.dispatch = (plugin, call) =>
    new Promise((resolve, reject) => {
      next += 1;
      const id = `c${Date.now().toString(36)}${next.toString(36)}`;
      const stop = ctx.setTimeout(() => {
        pending.delete(id);
        reject(surfaceError("TIMEOUT", `${plugin} did not answer within ${CALL_TIMEOUT_MS / 1000} seconds`));
      }, CALL_TIMEOUT_MS);
      pending.set(id, { plugin, resolve, reject, stop });
      emit("call", { id, ...call }, plugin);
    });

  ctx.effect(() => () => {
    hub.dispatch = null;
    for (const entry of pending.values()) {
      void entry.stop();
      entry.reject(surfaceError("UNAVAILABLE", "the phone bridge stopped"));
    }
    pending.clear();
  });
}
