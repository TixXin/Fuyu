import type { CommandView, DetailView, ListView, ViewAction, ViewListItem } from "@fuyu/plugin-services";
import { TEXT, type Locale } from "./text.ts";

export type Browser = "chrome" | "edge" | "brave";

export type Bookmark = {
  id: string;
  title: string;
  url: string;
  folder: string[];
  browser: Browser;
  profile: string;
  addedAt: number | null;
};

export type BookmarkFile = { browser: Browser; profile: string; path: string };

export const BROWSERS: readonly Browser[] = ["chrome", "edge", "brave"];
export const MAX_ROWS = 300;
const MAX_LIST_BYTES = 800_000;

const ROOT_DIRS: Readonly<Record<Browser, { mac: string[]; windows: string[] }>> = {
  chrome: { mac: ["Google", "Chrome"], windows: ["Google", "Chrome", "User Data"] },
  edge: { mac: ["Microsoft Edge"], windows: ["Microsoft", "Edge", "User Data"] },
  brave: { mac: ["BraveSoftware", "Brave-Browser"], windows: ["BraveSoftware", "Brave-Browser", "User Data"] },
};

const CHROME_EPOCH_MS = Date.UTC(1601, 0, 1);

export function profileRoots(platform: string, home: string, localAppData: string | undefined): { browser: Browser; parts: string[] }[] {
  if (platform === "darwin") return BROWSERS.map((browser) => ({ browser, parts: [home, "Library", "Application Support", ...ROOT_DIRS[browser].mac] }));
  if (platform === "win32" && localAppData) return BROWSERS.map((browser) => ({ browser, parts: [localAppData, ...ROOT_DIRS[browser].windows] }));
  return [];
}

export function isProfileDir(name: string): boolean {
  return name === "Default" || /^Profile \d+$/.test(name);
}

function chromeTime(value: unknown): number | null {
  if (typeof value !== "string" || !/^\d+$/.test(value) || value === "0") return null;
  const ms = CHROME_EPOCH_MS + Number(value.slice(0, -3) || "0");
  return Number.isFinite(ms) ? ms : null;
}

type RawNode = { type?: unknown; name?: unknown; url?: unknown; id?: unknown; guid?: unknown; date_added?: unknown; children?: unknown };

export function parseBookmarks(text: string, file: Omit<BookmarkFile, "path">): Bookmark[] {
  let data: { roots?: Record<string, RawNode> };
  try {
    data = JSON.parse(text);
  } catch {
    return [];
  }
  const found: Bookmark[] = [];
  const walk = (node: RawNode, folder: string[], depth: number) => {
    if (!node || typeof node !== "object" || depth > 40) return;
    if (node.type === "url" && typeof node.url === "string" && isWebLink(node.url)) {
      const id = String(node.guid ?? node.id ?? node.url);
      found.push({ id: `${file.browser}:${file.profile}:${id}`, title: typeof node.name === "string" && node.name ? node.name : node.url, url: node.url, folder, browser: file.browser, profile: file.profile, addedAt: chromeTime(node.date_added) });
      return;
    }
    if (!Array.isArray(node.children)) return;
    const next = depth === 0 ? folder : [...folder, typeof node.name === "string" ? node.name : ""];
    for (const child of node.children) walk(child as RawNode, next, depth + 1);
  };
  for (const root of Object.values(data?.roots ?? {})) walk(root, [], 0);
  return found;
}

function isWebLink(value: string): boolean {
  try {
    return /^https?:$/.test(new URL(value).protocol);
  } catch {
    return false;
  }
}

export function hostOf(url: string): string {
  try {
    return new URL(url).host.replace(/^www\./, "");
  } catch {
    return url;
  }
}

export function searchBookmarks(bookmarks: readonly Bookmark[], query: string): Bookmark[] {
  const tokens = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const scored: { bookmark: Bookmark; score: number }[] = [];
  for (const bookmark of bookmarks) {
    const title = bookmark.title.toLowerCase();
    const url = bookmark.url.toLowerCase();
    const folder = bookmark.folder.join("/").toLowerCase();
    let score = 0;
    let ok = true;
    for (const token of tokens) {
      if (title.startsWith(token)) score += 3;
      else if (title.includes(token)) score += 2;
      else if (url.includes(token)) score += 1;
      else if (folder.includes(token)) score += 0.5;
      else {
        ok = false;
        break;
      }
    }
    if (ok) scored.push({ bookmark, score });
  }
  return scored.sort((a, b) => b.score - a.score || (b.bookmark.addedAt ?? 0) - (a.bookmark.addedAt ?? 0)).map((entry) => entry.bookmark);
}

function formatDate(ms: number | null, locale: Locale): string {
  if (ms === null) return "";
  return new Date(ms).toLocaleDateString(locale === "zh-CN" ? "zh-CN" : "en-US", { year: "numeric", month: "short", day: "numeric" });
}

export function bookmarkActions(bookmark: Bookmark, locale: Locale): ViewAction[] {
  const text = TEXT[locale];
  return [
    { id: "open", title: text.open, icon: "globe", openUrl: bookmark.url, primary: true },
    { id: "details", title: text.details, shortcut: "mod+d" },
    { id: "copy-url", title: text.copyUrl, icon: "clipboard", shortcut: "mod+c", copy: bookmark.url },
    { id: "copy-markdown", title: text.copyMarkdown, shortcut: "mod+shift+c", copy: `[${bookmark.title.replace(/[[\]]/g, "")}](${bookmark.url})` },
  ];
}

function listItem(bookmark: Bookmark, locale: Locale): ViewListItem {
  const folder = bookmark.folder.filter(Boolean).at(-1);
  return {
    id: bookmark.id,
    title: bookmark.title,
    subtitle: hostOf(bookmark.url),
    icon: "star",
    accessories: folder ? [{ text: folder }] : [],
    actions: bookmarkActions(bookmark, locale),
  };
}

function fitRows(bookmarks: readonly Bookmark[], locale: Locale): { bookmark: Bookmark; item: ViewListItem }[] {
  const rows: { bookmark: Bookmark; item: ViewListItem }[] = [];
  const encoder = new TextEncoder();
  let left = MAX_LIST_BYTES;
  for (const bookmark of bookmarks) {
    if (rows.length === MAX_ROWS) break;
    const item = listItem(bookmark, locale);
    const size = encoder.encode(JSON.stringify(item)).length;
    if (size > left) continue;
    left -= size;
    rows.push({ bookmark, item });
  }
  return rows;
}

export function listView(bookmarks: readonly Bookmark[], query: string, locale: Locale, files: number): ListView {
  const text = TEXT[locale];
  const rows = fitRows(searchBookmarks(bookmarks, query), locale);
  const browsers = BROWSERS.filter((browser) => rows.some(({ bookmark }) => bookmark.browser === browser));
  return {
    type: "list",
    navigationTitle: text.title,
    searchBar: { placeholder: text.placeholder, filtering: "plugin", throttle: true },
    sections: browsers.map((browser) => ({
      id: browser,
      title: text.browsers[browser],
      items: rows.filter(({ bookmark }) => bookmark.browser === browser).map(({ item }) => item),
    })),
    emptyView: files === 0 ? { title: text.noBrowser, description: text.noBrowserHint, icon: "star" } : { title: query.trim() ? text.noMatch : text.empty, icon: "search" },
  };
}

export function detailView(bookmark: Bookmark, locale: Locale): DetailView {
  const text = TEXT[locale];
  const folder = bookmark.folder.filter(Boolean).join(" / ");
  const added = formatDate(bookmark.addedAt, locale);
  return {
    type: "detail",
    navigationTitle: bookmark.title,
    markdown: `## ${bookmark.title.replace(/[\r\n]+/g, " ")}\n\n${bookmark.url}`,
    metadata: [
      { label: text.browser, text: text.browsers[bookmark.browser], tags: [{ text: bookmark.profile }] },
      ...(folder ? [{ label: text.folder, text: folder }] : []),
      ...(added ? [{ label: text.added, text: added }] : []),
      { separator: true },
      { label: text.link, link: { url: bookmark.url, text: hostOf(bookmark.url) } },
    ],
    actions: bookmarkActions(bookmark, locale).filter((action) => action.id !== "details"),
  };
}

export function viewFor(bookmarks: readonly Bookmark[], args: unknown, query: string, locale: Locale, files: number): CommandView {
  const id = args && typeof args === "object" && typeof (args as { id?: unknown }).id === "string" ? (args as { id: string }).id : null;
  const bookmark = id ? bookmarks.find((item) => item.id === id) : undefined;
  if (bookmark) return detailView(bookmark, locale);
  return listView(bookmarks, query, locale, files);
}
