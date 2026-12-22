import type { FileHit } from "./model.ts";

export const SEARCH_SOURCE_ID = "@fuyu/file-search";
export const SEARCH_LIMIT = 6;
export const SEARCH_TIMEOUT_MS = 1500;
export const SETTLE_MS = 150;

export interface FileSearchItem {
  id: string;
  title: string;
  subtitle: string;
  icon: "file" | "folder";
  score: number;
  dedupe: string;
}

export interface FileSearchSource {
  id: string;
  label: { "zh-CN": string; en: string };
  icon: "file";
  keyword: string;
  order: number;
  minLength: number;
  timeoutMs: number;
  search(query: { text: string; id?: string }, options: { limit: number; signal?: AbortSignal }): Promise<FileSearchItem[]>;
  run(item: FileSearchItem): Promise<void>;
}

export interface SearchSourcesApi {
  register(spec: FileSearchSource): () => void;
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

export function fileScore(text: string, name: string): number {
  const query = text.trim().toLowerCase();
  const lower = name.toLowerCase();
  const stem = lower.replace(/\.[^.]+$/, "");
  if (lower === query || stem === query) return 0.85;
  if (lower.startsWith(query)) return 0.7;
  return 0.5;
}

export function fileSearchItems(text: string, hits: readonly FileHit[], limit: number): FileSearchItem[] {
  return hits.slice(0, Math.min(limit, SEARCH_LIMIT)).map((hit) => ({
    id: hit.path,
    title: hit.name,
    subtitle: hit.folder,
    icon: hit.isDir ? "folder" : "file",
    score: fileScore(text, hit.name),
    dedupe: hit.path.toLowerCase(),
  }));
}

export function fileSearchSource(
  find: (text: string) => Promise<readonly FileHit[]>,
  open: (path: string) => Promise<unknown>,
  settle: () => Promise<void>,
  locate: (path: string) => Promise<FileHit | null> = async () => null,
): FileSearchSource {
  return {
    id: SEARCH_SOURCE_ID,
    label: { "zh-CN": "文件", en: "Files" },
    icon: "file",
    keyword: "f",
    order: 70,
    minLength: 2,
    timeoutMs: SEARCH_TIMEOUT_MS,
    search: async ({ text, id }, { limit, signal }) => {
      const kept = id ? await locate(id) : null;
      if (kept) return fileSearchItems(text, [kept], 1);
      await settle();
      if (signal?.aborted) return [];
      return fileSearchItems(text, await find(text), limit);
    },
    run: async (item) => {
      await open(item.id);
    },
  };
}
