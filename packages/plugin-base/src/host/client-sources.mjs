import { TIER } from "./tiers.mjs";
import { DEV_PREFIX, SOURCE } from "./sources.mjs";

const ACTIVE = 2;
const HELD = Object.freeze({ clients: [], slots: [], slotPoints: {}, desktopWidgets: null, held: true });

export function sourcesOf(ctx, peer, gate, workerPool = null, isolated = null) {
  return () =>
    [...ctx.loader.entries()].flatMap((entry) => {
      const meta = entry.options[SOURCE];
      if (!meta?.root || meta.rejected) return [];
      const { id } = entry.options;
      const prefix = meta.source === "dev" ? `${DEV_PREFIX}/${id}` : null;
      const entryTier = entry.options[TIER];
      const active =
        entryTier === "restricted"
          ? Boolean(peer?.running(id))
          : entryTier === "worker"
            ? Boolean(workerPool?.running(id))
            : entryTier === "process"
              ? Boolean(isolated?.running(id))
              : entry.innerFiber?.state === ACTIVE;
      const dormant =
        !active &&
        entry.options.disabled !== true &&
        (entryTier === "restricted" ? peer?.statusOf(id)?.state === "dormant" : gate.verdict(entry)?.state === "dormant");
      return [
        {
          id,
          dir: meta.root,
          prefix,
          clients: meta.clients ?? [],
          slots: meta.declared?.slots ?? [],
          slotPoints: meta.declared?.slotPoints ?? {},
          official: Boolean(meta.official),
          displayName: meta.displayName ?? null,
          icon: meta.icon ?? null,
          desktopWidgets: meta.desktopWidgets ?? null,
          experimental: meta.declared?.experimental ?? [],
          permissions: meta.declared?.permissions ?? [],
          active,
          dormant,
          ...(entryTier === "restricted" ? HELD : {}),
        },
      ];
    });
}

export function createClientWaker({ ctx, peer, workerPool = null, isolated = null, activation, unloading }) {
  return async (plugin, window = "") => {
    if (typeof plugin !== "string" || !plugin) return { plugin: "", window, active: false };
    if (peer?.isRestricted(plugin)) {
      const result = await peer.forPlugin("client.wake", plugin, { window });
      ctx.clients.recheck();
      return result ?? { plugin, window, active: Boolean(peer.running(plugin)) };
    }
    const entry = activation.entryOf(plugin);
    if (!entry || entry.options.disabled === true) return { plugin, window, active: false };
    const entryTier = entry.options[TIER];
    const alreadyRunning =
      entryTier === "worker"
        ? Boolean(workerPool?.running(plugin))
        : entryTier === "process"
          ? Boolean(isolated?.running(plugin))
          : entry.innerFiber?.state === ACTIVE;
    if (alreadyRunning) {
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
