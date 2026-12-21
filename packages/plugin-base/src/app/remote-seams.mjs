import { safeContributionId } from "./builtinSeam.mjs";
import { EXTENSIONS_BRIDGE_NAME, REMOTE_CALLBACK_PREFIX, cloneData } from "./extensionsHelpers.mjs";
import { SEAM_TABLE } from "./remote-seam-specs.mjs";
import { pluginId } from "../host/clients.mjs";
import { entryOf } from "../host/owner.mjs";
import { SOURCE } from "../host/sources.mjs";

export const LEGACY_SEAM_SUNSET_VERSION = "0.5.0";

export function installRemoteSeams(ctx, link) {
  const activeTokens = new Map();
  const notedMigration = new Set();
  const searchRecords = new Map();
  const stopAccessors = [];

  const noteMigration = (caller, seam, point) => {
    const plugin = pluginId(caller) ?? "plugin";
    const key = `${plugin}\0${seam}`;
    if (notedMigration.has(key)) return;
    notedMigration.add(key);
    const isDev = entryOf(caller)?.options?.[SOURCE]?.source === "dev";
    const log = caller.logger?.(plugin) ?? ctx.logger?.(plugin);
    const msg = `legacy seam "${seam}" is bridged across the worker boundary until ${LEGACY_SEAM_SUNSET_VERSION}; migrate to ctx.extensions.contribute("${point}", ...)`;
    if (isDev) log?.warn?.(msg);
    else log?.info?.(msg);
  };

  const buildApiFor = (item, caller) => {
    const register = (spec) => {
      const plugin = pluginId(caller);
      noteMigration(caller, item.seam, item.point);
      const built = item.build(spec, plugin, 0);
      const contributionId = safeContributionId(built.id);
      const off = caller.extensions.contribute(item.point, {
        id: contributionId,
        order: built.order,
        data: built.data,
        handler: built.handler,
      });
      if (item.search && plugin) {
        const recKey = `${plugin}\0${built.id}`;
        const rec = { contributionId, order: built.order, data: built.data, rev: 0 };
        searchRecords.set(recKey, rec);
        return () => {
          if (searchRecords.get(recKey) === rec) searchRecords.delete(recKey);
          return off();
        };
      }
      return () => off();
    };
    const api = { register };
    for (const alias of item.aliases ?? []) api[alias] = register;
    if (item.search) {
      api.changed = (id) => {
        const plugin = pluginId(caller);
        const rec = plugin ? searchRecords.get(`${plugin}\0${String(id ?? "")}`) : null;
        if (!rec) return false;
        rec.rev += 1;
        rec.data = { ...rec.data, rev: rec.rev };
        const command = `${REMOTE_CALLBACK_PREFIX}${item.point}:${rec.contributionId}`;
        void link.remoteService(
          EXTENSIONS_BRIDGE_NAME,
          "contribute",
          { point: item.point, id: rec.contributionId, data: cloneData(rec.data), command, order: rec.order },
          { plugin },
        ).catch(() => null);
        return true;
      };
      api.sources = () => [];
    }
    return Object.freeze(api);
  };

  for (const item of SEAM_TABLE) {
    if (ctx.reflect?.accessor) {
      stopAccessors.push(
        ctx.reflect.accessor(item.accessor, {
          get() {
            return activeTokens.has(item.seam) ? buildApiFor(item, this) : undefined;
          },
        }),
      );
    }
  }

  return {
    sync(seams) {
      if (!Array.isArray(seams)) return;
      const wanted = new Set(seams.filter((s) => typeof s === "string" && SEAM_TABLE.some((t) => t.seam === s)));
      for (const [name, unprovide] of [...activeTokens.entries()]) {
        if (wanted.has(name)) continue;
        activeTokens.delete(name);
        try { unprovide(); } catch {}
      }
      for (const item of SEAM_TABLE) {
        if (!wanted.has(item.seam) || activeTokens.has(item.seam)) continue;
        activeTokens.set(item.seam, ctx.provide(item.seam, buildApiFor(item, ctx)));
      }
    },
    dispose() {
      for (const unprovide of activeTokens.values()) {
        try { unprovide(); } catch {}
      }
      activeTokens.clear();
      for (const stop of stopAccessors.splice(0)) {
        try { stop(); } catch {}
      }
    },
  };
}
