import { defineService } from "@fuyu/plugin-services";
import { SOURCE } from "./callerLayer.mjs";

const TIMER_PLUGIN = "timer";
const RUST_ANSWER_MS = 120_000;

export const kernelCountdownsV1 = defineService("kernel.countdowns/v1", { methods: { standby: { timeoutMs: RUST_ANSWER_MS } } });

function requireTimer(ctx, caller) {
  const entry = caller?.plugin === TIMER_PLUGIN && !caller.window && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === TIMER_PLUGIN) : null;
  if (entry?.options?.[SOURCE]?.source === "builtin") return;
  throw Object.assign(new Error(`${kernelCountdownsV1.name} is only for the host part of the built-in timer`), { code: "forbidden" });
}

export function provideKernelCountdownsService(ctx) {
  return ctx.services.provide(kernelCountdownsV1, {
    standby: async (params, caller) => {
      requireTimer(ctx, caller);
      return ctx.rust.call("timers.standby", { timers: params?.timers, merged: params?.merged });
    },
  });
}
