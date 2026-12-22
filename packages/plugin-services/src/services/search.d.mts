import type { ServiceDefinition } from "../define.mjs";

export type SearchLabel = { "zh-CN": string; en: string };

export type SearchLocale = "zh-CN" | "en";

export type SearchSourceKind = "catalog" | "query" | "both";

export type SearchSourceInfo = {
  id: string;
  label: SearchLabel;
  icon: string | null;
  keyword: string | null;
  /** Another source registered the same keyword first, so this one's keyword does nothing. */
  keywordTaken: boolean;
  order: number;
  kind: SearchSourceKind;
  /** `timeout`, or the message the source last failed with; `null` when its last call went fine. */
  lastError: string | null;
  lastMs: number | null;
  /** (from Fuyu 0.3.17-beta.6) The plugin that registered this source, or `null` for a built-in one; older Fuyu leaves it out. A `page` from its `run` opens only that plugin's own `island.page/v1` pages. */
  plugin?: string | null;
};

export type SearchCatalogItem = {
  source: string;
  id: string;
  title: string;
  subtitle?: string;
  icon?: string;
  keywords?: string[];
  keyword?: string;
  dedupe?: string;
};

export type SearchQueryItem = {
  source: string;
  id: string;
  title: string;
  subtitle?: string;
  icon?: string;
  /** How well the source thinks the item matches, from 0 to 1. */
  score: number;
  dedupe?: string;
};

export type SearchRunResult = {
  keepOpen: boolean;
  message: string | null;
  /** An island page to open after running; only built-in sources can ask for one. */
  page: string | null;
  /** Text the island puts on the clipboard. */
  copy: string | null;
};

export type SearchMethods = {
  /** Opens search on the island with `query` in the box; at most 500 characters. */
  open(params?: { query?: string }): { opened: true };
  sources(): { sources: SearchSourceInfo[] };
  /** Leaves clipboard entries out unless the calling plugin declares `clipboard:read` and the user has granted it. */
  catalog(params?: { locale?: SearchLocale }): { sources: SearchSourceInfo[]; items: SearchCatalogItem[] };
  query(params: { seq: number; text: string; source?: string; locale?: SearchLocale }): { seq: number; items: SearchQueryItem[]; pending: string[] };
  /** `title` (from Fuyu 0.4.0-beta.2; older Fuyu ignores it) lets a pinned result run after Fuyu forgot it: a source with `search` is asked for that title once more. */
  run(params: { source: string; id: string; title?: string; text?: string; locale?: SearchLocale }): SearchRunResult;
};

export type SearchEvents = {
  changed: {};
  results: { seq: number; source: string; items: SearchQueryItem[] };
  open: { query: string; summoned?: boolean };
};

/** `permission-undeclared` and `forbidden` come from `run`: a clipboard entry needs `clipboard:read` declared and granted, and a plugin installed by hand can only run its own commands. */
export type SearchErrorCode = "bad-params" | "permission-undeclared" | "forbidden" | "not-found" | "timeout" | "failed";

/** @since 0.3.15-beta.3 */
export const searchV1: ServiceDefinition<SearchMethods, SearchEvents, {}>;
