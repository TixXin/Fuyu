import builtinsCatalog from "../../features/builtins.json" with { type: "json" };
import type { BuiltinPlugin } from "../../features/plugin-kernel/types.ts";
import type { IslandFeatures } from "../island/features.ts";
import type { BuiltinPage } from "../island/types.ts";

type RawManifestPlugin = {
  id?: unknown;
  defaultOff?: unknown;
  islandPage?: unknown;
};

const ALL_BUILTIN_PAGES: readonly BuiltinPage[] = [
  "todo",
  "music",
  "calendar",
  "shelf",
  "clipboard",
  "screenshots",
  "timer",
  "translation",
  "agents",
];

export function islandFeaturesFromBuiltins(
  plugins: readonly BuiltinPlugin[] | null,
  catalog: { plugins?: unknown } = builtinsCatalog,
): IslandFeatures {
  const byId = new Map<string, BuiltinPlugin>();
  for (const item of plugins ?? []) byId.set(item.id, item);

  const rawPlugins = Array.isArray(catalog?.plugins) ? (catalog.plugins as RawManifestPlugin[]) : [];
  const pageEnabled = new Map<string, boolean>();
  for (const entry of rawPlugins) {
    const id = typeof entry?.id === "string" ? entry.id : "";
    const page = typeof entry?.islandPage === "string" ? entry.islandPage : "";
    if (!id || !page) continue;
    const runtime = byId.get(id);
    const enabled = runtime ? runtime.enabled : entry.defaultOff !== true;
    pageEnabled.set(page, enabled);
  }

  const out: Record<string, boolean> = {};
  for (const page of ALL_BUILTIN_PAGES) {
    out[page] = pageEnabled.get(page) ?? false;
  }
  const messagesRuntime = byId.get("messages");
  const messagesOn = messagesRuntime ? messagesRuntime.enabled : true;
  out.qq = messagesOn && messagesRuntime?.config.qq !== false;
  out.wechat = messagesOn && messagesRuntime?.config.wechat === true;
  out.qqMail = messagesOn && messagesRuntime?.config.mail === true;
  out.clipboardScreenshots = Boolean(out.clipboard && out.screenshots);

  return out as IslandFeatures;
}
