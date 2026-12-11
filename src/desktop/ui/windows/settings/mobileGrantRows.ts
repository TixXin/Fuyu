import type { MobileDeclaredPlugin } from "@fuyu/plugin-services";
import type { MobileSurfaceGrant, MobileSurfaceLevel } from "../../features/plugin-kernel/mobile-surface/api";
import type { PluginMobileGrantText } from "../../i18n/sections/settings/pluginMobileGrant.ts";

export const MOBILE_GATEWAY_ID = "@fuyu/mobile-bridge";
const CLIPBOARD = "builtin:clipboard";
const DESKTOP = "builtin:desktop";
const ORDER: readonly MobileSurfaceLevel[] = ["read", "write", "control"];

export type MobileGrantSwitch = {
  key: string;
  level: MobileSurfaceLevel;
  revokeLevel: MobileSurfaceLevel;
  title: string;
  description: string;
  granted: boolean;
  confirm: boolean;
};

export type MobileGrantOwner = {
  pluginId: string;
  title: string;
  builtin: boolean;
  anyGranted: boolean;
  switches: MobileGrantSwitch[];
};

type Localized = { "zh-CN"?: string; en?: string } | null;

function pick(name: Localized, locale: string, fallback: string): string {
  const text = locale === "en" ? name?.en ?? name?.["zh-CN"] : name?.["zh-CN"] ?? name?.en;
  return text && text.trim() ? text : fallback;
}

function grantOf(grants: MobileSurfaceGrant[], pluginId: string): MobileSurfaceGrant {
  return grants.find((grant) => grant.pluginId === pluginId) ?? { pluginId, read: false, write: false, control: false, builtin: pluginId.startsWith("builtin:"), updatedAt: 0 };
}

function clipboardOwner(grants: MobileSurfaceGrant[], text: PluginMobileGrantText): MobileGrantOwner {
  const grant = grantOf(grants, CLIPBOARD);
  return {
    pluginId: CLIPBOARD,
    title: text.clipboard.title,
    builtin: true,
    anyGranted: grant.read || grant.write || grant.control,
    switches: [
      { key: "write", level: "write", revokeLevel: "read", ...text.clipboard.write, granted: grant.read && grant.write, confirm: false },
      { key: "control", level: "control", revokeLevel: "control", ...text.clipboard.control, granted: grant.control, confirm: true },
    ],
  };
}

function desktopOwner(grants: MobileSurfaceGrant[], text: PluginMobileGrantText): MobileGrantOwner {
  const grant = grantOf(grants, DESKTOP);
  return {
    pluginId: DESKTOP,
    title: text.desktop.title,
    builtin: true,
    anyGranted: grant.read || grant.write || grant.control,
    switches: [{ key: "control", level: "control", revokeLevel: "read", ...text.desktop.control, granted: grant.control, confirm: true }],
  };
}

function pluginOwner(declared: MobileDeclaredPlugin, grants: MobileSurfaceGrant[], text: PluginMobileGrantText, locale: string): MobileGrantOwner {
  const grant = grantOf(grants, declared.plugin);
  const top = Math.max(0, ...declared.surfaces.map((surface) => ORDER.indexOf(surface.level)));
  const levels = ORDER.filter((level, index) => index <= top && (level === "read" || declared.surfaces.some((surface) => surface.level === level)));
  return {
    pluginId: declared.plugin,
    title: pick(declared.displayName, locale, declared.plugin),
    builtin: false,
    anyGranted: grant.read || grant.write || grant.control,
    switches: levels.map((level) => ({ key: level, level, revokeLevel: level, ...text.levels[level], granted: grant[level], confirm: level === "control" })),
  };
}

export function mobileGrantOwners(viewing: string, declared: MobileDeclaredPlugin[], grants: MobileSurfaceGrant[], text: PluginMobileGrantText, locale: string): MobileGrantOwner[] {
  const plugins = declared.map((plugin) => pluginOwner(plugin, grants, text, locale));
  if (viewing === MOBILE_GATEWAY_ID) return [clipboardOwner(grants, text), desktopOwner(grants, text), ...plugins];
  return plugins.filter((owner) => owner.pluginId === viewing);
}

export function ownerTitles(owners: MobileGrantOwner[]): Map<string, string> {
  return new Map(owners.map((owner) => [owner.pluginId, owner.title]));
}
