import { TIER } from "./peer.mjs";
import { DEV_PREFIX, SOURCE } from "./sources.mjs";

const ACTIVE = 2;

export function sourcesOf(ctx, peer, gate) {
  return () =>
    [...ctx.loader.entries()].flatMap((entry) => {
      const meta = entry.options[SOURCE];
      if (!meta?.root || meta.rejected) return [];
      const { id } = entry.options;
      const prefix = meta.source === "dev" ? `${DEV_PREFIX}/${id}` : null;
      const restricted = entry.options[TIER] === "restricted";
      const active = restricted ? Boolean(peer?.running(id)) : entry.innerFiber?.state === ACTIVE;
      const dormant =
        !active &&
        entry.options.disabled !== true &&
        (restricted ? peer?.statusOf(id)?.state === "dormant" : gate.verdict(entry)?.state === "dormant");
      return [
        {
          id,
          dir: meta.root,
          prefix,
          clients: meta.clients ?? [],
          slots: meta.declared?.slots ?? [],
          displayName: meta.displayName ?? null,
          icon: meta.icon ?? null,
          desktopWidgets: meta.desktopWidgets ?? null,
          experimental: meta.declared?.experimental ?? [],
          permissions: meta.declared?.permissions ?? [],
          active,
          dormant,
        },
      ];
    });
}

export function createClientWaker({ ctx, peer, activation, unloading }) {
  return async (plugin, window = "") => {
    if (typeof plugin !== "string" || !plugin) return { plugin: "", window, active: false };
    if (peer?.isRestricted(plugin)) {
      const result = await peer.forPlugin("client.wake", plugin, { window });
      ctx.clients.recheck();
      return result ?? { plugin, window, active: Boolean(peer.running(plugin)) };
    }
    const entry = activation.entryOf(plugin);
    if (!entry || entry.options.disabled === true) return { plugin, window, active: false };
    if (entry.innerFiber?.state === ACTIVE) {
      unloading.touch(plugin);
      ctx.clients.recheck();
      return { plugin, window, active: true };
    }
    const ok = await activation.activate(plugin, "client");
    if (ok) unloading.touch(plugin);
    ctx.clients.recheck();
    return { plugin, window, active: Boolean(ok) };
  };
}
