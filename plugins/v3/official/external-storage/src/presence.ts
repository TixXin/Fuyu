import type { Context } from "@fuyu/plugin-base";
import { defineService } from "@fuyu/plugin-base/services";

export const STORAGE_SERVICE = defineService<Record<string, never>, { connected: null }>("fuyu.external-storage/v1", {
  methods: {},
  events: { connected: true },
});

export function bindStoragePresence(ctx: Context): void {
  try {
    const services = (ctx as unknown as { services?: { get?: Context["services"]["get"] } }).services;
    const off = services?.get?.(STORAGE_SERVICE).on("connected", () => {});
    if (typeof off === "function") {
      ctx.effect(() => () => {
        void off();
      }, "external-storage presence");
    }
  } catch {
    return;
  }
}

export function watchStoragePresence(ctx: Context, onChange: (connected: boolean) => void): void {
  try {
    const services = (ctx as unknown as { services?: { provide?: Context["services"]["provide"] } }).services;
    if (typeof services?.provide !== "function") return;
    const provider = services.provide(STORAGE_SERVICE, {});
    provider.onInterest?.((events) => {
      onChange(events.includes("connected"));
    });
  } catch {
    return;
  }
}
