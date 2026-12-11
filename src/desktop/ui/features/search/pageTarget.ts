import { pluginIslandPage, type IslandPageCandidate } from "../plugin-kernel/islandPageRequest.ts";

export const OPENABLE_PAGES: ReadonlySet<string> = new Set(["todo", "calendar", "music", "clipboard", "shelf", "screenshots", "timer", "qq", "agents", "translation"]);

export function pageTarget(page: string | null | undefined, plugin: string | null, pages: readonly IslandPageCandidate[]): string | null {
  if (!page) return null;
  if (OPENABLE_PAGES.has(page)) return page;
  if (!plugin) return null;
  return pluginIslandPage({ pluginId: plugin, page }, pages);
}

export function sourcePlugin(source: object): string | null {
  const plugin = (source as { plugin?: unknown }).plugin;
  return typeof plugin === "string" && plugin ? plugin : null;
}
