import { EXTENSION_POINTS } from "../protocol.mjs";
import { ownerOf } from "./owner.mjs";

const SEAMS = new Set(EXTENSION_POINTS);

export const seamsIn = (names) => (Array.isArray(names) ? names.filter((name) => SEAMS.has(name)) : []);

export function declaredSeams(meta) {
  return seamsIn([...(meta?.inject?.required ?? []), ...(meta?.inject?.optional ?? [])]);
}

export function watchSeamUse(ctx, onUse) {
  return ctx.on("internal/plugin", (fiber) => {
    if (fiber.uid === null) return;
    const seams = seamsIn(Object.keys(fiber.inject ?? {}));
    const plugin = seams.length > 0 ? ownerOf(fiber) : null;
    if (plugin) onUse(plugin, seams);
  });
}

export function trackUnreachableSeams(ctx) {
  const waiting = new Map();
  watchSeamUse(ctx, (plugin, seams) => {
    const known = waiting.get(plugin) ?? new Set();
    waiting.set(plugin, known);
    for (const seam of seams.filter((name) => !known.has(name))) {
      known.add(seam);
      ctx.logger(plugin).warn(`${plugin} waits for ${seam}, which only the main plugin host has; what it adds there stays off`);
    }
  });
  return { statusOf: (plugin, state) => (state === "running" && waiting.has(plugin) ? { waitingFor: [...waiting.get(plugin)] } : null) };
}
