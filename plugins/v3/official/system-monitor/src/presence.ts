import type { Context } from "@fuyu/plugin-base";
import { MONITOR_SERVICE } from "./protocol.ts";

export function bindMonitorPresence(ctx: Context): void {
  try {
    const services = (ctx as unknown as { services?: { get?: Context["services"]["get"] } }).services;
    const off = services?.get?.(MONITOR_SERVICE).on("connected", () => {});
    if (typeof off === "function") {
      ctx.effect(() => () => {
        void off();
      }, "system-monitor presence");
    }
  } catch {
    return;
  }
}

export type MonitorInterest = "bar" | "page";
export type HoldInterest = (interest: MonitorInterest) => () => void;

export function interestHolder(ctx: Context): HoldInterest {
  return (interest) => {
    try {
      const services = (ctx as unknown as { services?: { get?: Context["services"]["get"] } }).services;
      const off = services?.get?.(MONITOR_SERVICE).on(interest, () => {});
      return () => void off?.();
    } catch {
      return () => {};
    }
  };
}

export function watchMonitorPresence(ctx: Context, onChange: (interest: readonly string[]) => void): void {
  try {
    const services = (ctx as unknown as { services?: { provide?: Context["services"]["provide"] } }).services;
    if (typeof services?.provide !== "function") return;
    const provider = services.provide(MONITOR_SERVICE, {});
    provider.onInterest?.(onChange);
  } catch {
    return;
  }
}
