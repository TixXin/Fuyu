import type { SettingsPluginHostText } from "../../i18n/sections/settings/pluginHost";
import type { CapabilityItem } from "./pluginMarketModel";
import { BUILTIN_PROVIDES } from "./pluginServiceStatus.ts";

const SELF_EXPLANATORY = new Set<CapabilityItem["kind"]>(["runPrograms", "files", "nodeSensitive", "nodeApis"]);

export function serviceName(service: string, names: SettingsPluginHostText["builtinNames"]): string {
  const known = names as Readonly<Record<string, string | undefined>>;
  const provider = Object.entries(BUILTIN_PROVIDES).find(([, services]) => services?.includes(service))?.[0] ?? service.split("/")[0];
  return known[provider] ?? service;
}

export function plainCapabilityDetail(item: CapabilityItem, text: Pick<SettingsPluginHostText, "builtinNames">): string[] {
  if (SELF_EXPLANATORY.has(item.kind)) return [];
  return item.kind === "replaces" ? item.detail.map((service) => serviceName(service, text.builtinNames)) : item.detail;
}
