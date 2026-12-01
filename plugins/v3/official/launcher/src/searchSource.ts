import type { AppEntry } from "./model.ts";

export const SEARCH_SOURCE_ID = "@fuyu/launcher";

export interface SearchSourcesApi {
  register(spec: LauncherSearchSource): () => void;
  changed(id: string): boolean;
}

export function searchSourcesApi(ctx: unknown): SearchSourcesApi | null {
  try {
    const api = (ctx as { searchSources?: unknown }).searchSources;
    return api && typeof api === "object" && typeof (api as SearchSourcesApi).register === "function" ? (api as SearchSourcesApi) : null;
  } catch {
    return null;
  }
}

export function withSearchSources(ctx: unknown, use: (api: SearchSourcesApi) => void): void {
  const inject = (ctx as { inject?: unknown }).inject;
  if (typeof inject !== "function") return;
  inject.call(ctx, ["search.sources"], (inner: unknown) => {
    const api = searchSourcesApi(inner);
    if (api) use(api);
  });
}

export interface LauncherSearchItem {
  id: string;
  title: string;
  subtitle?: string;
  icon: "app-window";
  dedupe: string;
}

export interface LauncherSearchSource {
  id: string;
  label: { "zh-CN": string; en: string };
  icon: "app-window";
  order: number;
  items(): LauncherSearchItem[];
  run(item: LauncherSearchItem): Promise<void>;
}

export function launcherSearchItems(apps: readonly AppEntry[], excluded: readonly string[]): LauncherSearchItem[] {
  const hidden = new Set(excluded);
  return apps
    .filter((app) => !hidden.has(app.path))
    .map((app) => ({ id: app.path, title: app.name, ...(app.folder ? { subtitle: app.folder } : {}), icon: "app-window", dedupe: app.path.toLowerCase() }));
}

export function launcherSearchSource(apps: () => LauncherSearchItem[], launch: (path: string) => Promise<unknown>): LauncherSearchSource {
  return {
    id: SEARCH_SOURCE_ID,
    label: { "zh-CN": "应用", en: "Apps" },
    icon: "app-window",
    order: 10,
    items: apps,
    run: async (item) => {
      await launch(item.id);
    },
  };
}
