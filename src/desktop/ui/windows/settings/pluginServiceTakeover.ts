import type { ServiceEntry } from "@fuyu/plugin-base/services";
import type { PluginHostState } from "../../i18n/sections/settings/pluginHost";
import { BUILTIN_PROVIDES, stateOf } from "./pluginServiceStatus.ts";
import type { PluginStatus } from "./usePluginHostStatus";

export interface TakeoverPluginInfo {
  id: string;
  title: string;
  plugin: PluginStatus;
  managed: boolean;
}

export interface TakeoverCandidate {
  id: string;
  title: string;
  enabled: boolean;
  state: PluginHostState;
  active: boolean;
  restricted: boolean;
  managed: boolean;
}

export interface ServiceTakeoverRow {
  service: string;
  builtinId: string | null;
  builtinEnabled: boolean;
  activeProviderId: string | null;
  activeKind: "builtin" | "plugin" | "none";
  candidates: TakeoverCandidate[];
  hasConflict: boolean;
}

export interface TakeoverSwitchPlan {
  disable: string[];
  enable: string | null;
  restart: boolean;
  enableBuiltin: string | null;
}

function builtinOwnerFor(
  service: string,
  plugins: readonly PluginStatus[],
): string | null {
  for (const [id, provides] of Object.entries(BUILTIN_PROVIDES)) {
    if (provides?.includes(service)) return id;
  }
  const found = plugins.find((plugin) => (plugin.kind === "builtin" || plugin.kind === "essential") && plugin.provides?.includes(service));
  return found?.id ?? null;
}

export function buildServiceTakeoverRows({
  plugins,
  services,
  entries,
  builtins,
}: {
  plugins: readonly PluginStatus[] | null | undefined;
  services: readonly ServiceEntry[] | null | undefined;
  entries: readonly TakeoverPluginInfo[];
  builtins: readonly { id: string; enabled: boolean }[] | null | undefined;
}): ServiceTakeoverRow[] {
  const hostPlugins = plugins ?? [];
  const liveServices = services ?? [];
  const entryById = new Map(entries.map((entry) => [entry.id, entry]));
  const pluginById = new Map(hostPlugins.map((plugin) => [plugin.id, plugin]));
  const builtinById = new Map((builtins ?? []).map((item) => [item.id, item]));
  const liveByService = new Map(liveServices.map((item) => [item.name, item.plugin]));

  const candidatesByService = new Map<string, Set<string>>();
  const addCandidate = (service: string, pluginId: string) => {
    let set = candidatesByService.get(service);
    if (!set) {
      set = new Set();
      candidatesByService.set(service, set);
    }
    set.add(pluginId);
  };

  for (const entry of entries) {
    for (const service of entry.plugin.replaces ?? []) addCandidate(service, entry.id);
  }
  for (const plugin of hostPlugins) {
    if (plugin.kind === "third-party") {
      for (const service of plugin.replaces ?? []) addCandidate(service, plugin.id);
    }
    for (const replaced of plugin.replacedServices ?? []) {
      addCandidate(replaced.service, replaced.by);
    }
  }

  const rows: ServiceTakeoverRow[] = [];
  for (const [service, candidateIds] of candidatesByService) {
    const builtinId = builtinOwnerFor(service, hostPlugins);
    const builtinState = builtinId ? builtinById.get(builtinId) : undefined;
    const builtinHost = builtinId ? pluginById.get(builtinId) : undefined;
    const builtinEnabled = builtinId !== null && (builtinState ? builtinState.enabled : builtinHost ? stateOf(builtinHost) !== "disabled" : true);

    const replacedBy = builtinHost?.replacedServices?.find((item) => item.service === service)?.by ?? null;
    const liveOwner = liveByService.get(service) ?? replacedBy ?? (builtinId && builtinEnabled && builtinHost && stateOf(builtinHost) === "running" ? builtinId : null);

    const candidates: TakeoverCandidate[] = [...candidateIds]
      .map((id) => {
        const entry = entryById.get(id);
        const plugin = entry?.plugin ?? pluginById.get(id);
        const state: PluginHostState = plugin ? stateOf(plugin) : "disabled";
        const enabled = state !== "disabled";
        const restricted = plugin?.tier === "restricted";
        const managed = entry ? entry.managed : plugin?.source === "market" || plugin?.source === "manual";
        return {
          id,
          title: entry?.title ?? plugin?.name ?? id,
          enabled,
          state,
          active: liveOwner === id,
          restricted,
          managed,
        };
      })
      .sort((a, b) => Number(b.active) - Number(a.active) || Number(b.enabled) - Number(a.enabled) || a.title.localeCompare(b.title));

    if (candidates.length === 0) continue;

    const activeKind: "builtin" | "plugin" | "none" =
      liveOwner === null
        ? "none"
        : liveOwner === builtinId
          ? "builtin"
          : candidates.some((candidate) => candidate.id === liveOwner)
            ? "plugin"
            : "none";

    const enabledUnrestricted = candidates.filter((candidate) => candidate.enabled && !candidate.restricted);
    const hasConflict = enabledUnrestricted.length > 1;

    rows.push({
      service,
      builtinId,
      builtinEnabled,
      activeProviderId: liveOwner,
      activeKind,
      candidates,
      hasConflict,
    });
  }

  return rows.sort((a, b) => a.service.localeCompare(b.service));
}

export function planTakeoverSwitch(row: ServiceTakeoverRow, target: "builtin" | string): TakeoverSwitchPlan {
  if (target === "builtin") {
    const disable = row.candidates.filter((candidate) => candidate.enabled && candidate.managed).map((candidate) => candidate.id);
    const enableBuiltin = row.builtinId && !row.builtinEnabled ? row.builtinId : null;
    return { disable, enable: null, restart: false, enableBuiltin };
  }
  const chosen = row.candidates.find((candidate) => candidate.id === target);
  if (!chosen || !chosen.managed || chosen.restricted) {
    return { disable: [], enable: null, restart: false, enableBuiltin: null };
  }
  const disable = row.candidates.filter((candidate) => candidate.id !== target && candidate.enabled && candidate.managed).map((candidate) => candidate.id);
  const restart = chosen.enabled && !chosen.active;
  const enable = chosen.active ? null : chosen.id;
  return { disable, enable, restart, enableBuiltin: null };
}
