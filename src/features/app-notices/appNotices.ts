import type { IslandNotice } from "../../lib/island-notices/service";
import type { AppNotice, NoticeApp } from "./api";

export const APPS_KEY = "apps";
export const MAX_SELECTED_APPS = 50;
export const NOTICE_MS = 6000;
const OPEN_ACTION = "open:";

export type SelectedApp = { id: string; name: string };

export type AppRow = { id: string; name: string; checked: boolean; coveredBy: string | null };

function validId(id: string): boolean {
  if (id.length === 0 || id.length > 256) return false;
  for (const char of id) {
    const code = char.charCodeAt(0);
    if (code < 0x20 || code === 0x7f || char === "\"") return false;
  }
  return true;
}

export function readSelectedApps(config: Readonly<Record<string, unknown>>): SelectedApp[] {
  const raw = config[APPS_KEY];
  if (typeof raw !== "string") return [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return [];
  }
  if (!Array.isArray(parsed)) return [];
  const seen = new Set<string>();
  const apps: SelectedApp[] = [];
  for (const entry of parsed) {
    if (!entry || typeof entry !== "object") continue;
    const { id, name } = entry as Record<string, unknown>;
    if (typeof id !== "string") continue;
    const trimmed = id.trim();
    const key = trimmed.toLowerCase();
    if (!validId(trimmed) || seen.has(key)) continue;
    seen.add(key);
    apps.push({ id: trimmed, name: typeof name === "string" ? name.trim() : "" });
    if (apps.length === MAX_SELECTED_APPS) break;
  }
  return apps;
}

export function writeSelectedApps(apps: readonly SelectedApp[]): string {
  return JSON.stringify(apps.map(({ id, name }) => ({ id, name })));
}

function sameId(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

export function toggleApp(selected: readonly SelectedApp[], app: SelectedApp, on: boolean): SelectedApp[] {
  const rest = selected.filter((item) => !sameId(item.id, app.id));
  if (!on) return rest;
  if (rest.length >= MAX_SELECTED_APPS) return [...selected];
  return [...rest, { id: app.id, name: app.name }];
}

export function appRows(selected: readonly SelectedApp[], recent: readonly NoticeApp[]): AppRow[] {
  const rows: AppRow[] = [];
  const seen = new Set<string>();
  for (const app of recent) {
    const key = app.id.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const chosen = selected.find((item) => sameId(item.id, app.id));
    rows.push({ id: app.id, name: app.name || chosen?.name || app.id, checked: Boolean(chosen), coveredBy: app.coveredBy });
  }
  for (const app of selected) {
    if (seen.has(app.id.toLowerCase())) continue;
    rows.push({ id: app.id, name: app.name || app.id, checked: true, coveredBy: null });
  }
  return rows;
}

export function noticeTitle(notice: Pick<AppNotice, "appName" | "title">): string {
  const title = notice.title.trim();
  const app = notice.appName.trim();
  if (!title || title === app) return app;
  if (!app) return title;
  return `${app} · ${title}`;
}

export function openActionId(appId: string): string {
  return `${OPEN_ACTION}${appId}`;
}

export function appIdOfAction(action: string): string | null {
  return action.startsWith(OPEN_ACTION) && action.length > OPEN_ACTION.length ? action.slice(OPEN_ACTION.length) : null;
}

export function islandNoticeOf(notice: AppNotice, pluginId: string, openLabel: string): IslandNotice {
  return {
    pluginId,
    pluginName: null,
    title: noticeTitle(notice),
    body: notice.body,
    durationMs: NOTICE_MS,
    iconUrl: notice.icon,
    actions: [{ id: openActionId(notice.appId), title: openLabel }],
  };
}
