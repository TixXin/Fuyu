import type { IslandHoverCardActionIcon, IslandHoverCardContribution } from "../../features/plugin-kernel/islandContributions";
import {
  DEFAULT_HOVER_PREVIEW_SOURCES,
  type HoverPreviewEmptyAction,
  type HoverPreviewLayout,
  type HoverPreviewSource,
} from "../../lib/settings/hoverPreviewSettings.ts";
import type { IslandPage } from "./types";

export const PREVIEW_DRAWER_HEIGHT = 52;
export const PREVIEW_HEIGHT = 90;
export const PREVIEW_MIN_WIDTH = 400;
export const PREVIEW_DUAL_MIN_WIDTH = 468;
export const PREVIEW_ROTATE_MS = 4000;
export const PREVIEW_LEAVE_MS = 220;

export type PreviewCardKind =
  | "agent"
  | "meeting"
  | "music"
  | "unread"
  | "calendar"
  | "todo"
  | "timer"
  | "plugin"
  | "clock";

export type PreviewCardAction = {
  id: string;
  label: string;
  icon?: IslandHoverCardActionIcon;
};

export type PreviewCard = {
  id: string;
  kind: PreviewCardKind;
  urgent: boolean;
  page: IslandPage;
  title: string;
  subtitle: string;
  badge?: string;
  cover?: string | null;
  chips?: readonly string[];
  action?: PreviewCardAction;
  secondaryAction?: PreviewCardAction;
  contextual?: boolean;
};

export type PreviewSourceLine = {
  item: string;
  label?: string;
  page?: string;
  action?: string;
  priority: number;
};

export function previewHeight(collapsedHeight: number): number {
  return Math.max(collapsedHeight, 38) + PREVIEW_DRAWER_HEIGHT;
}

export function previewWidth(collapsedWidth: number, expandedWidth: number, dual = false): number {
  const minWidth = dual ? PREVIEW_DUAL_MIN_WIDTH : PREVIEW_MIN_WIDTH;
  const target = Math.max(collapsedWidth + 40, minWidth);
  const cap = Math.max(expandedWidth, collapsedWidth, minWidth);
  return Math.max(collapsedWidth, Math.min(cap, target));
}

function classifyLine(line: PreviewSourceLine): { kind: PreviewCardKind; urgent: boolean; page: IslandPage } {
  const id = line.item.toLowerCase();
  if (id.includes("agent") || id.includes("approval") || line.page === "agents") {
    return { kind: "agent", urgent: line.priority >= 60, page: "agents" };
  }
  if (id.includes("meeting") || id.includes("calendar") || line.page === "calendar") {
    return { kind: id.includes("meeting") ? "meeting" : "calendar", urgent: id.includes("meeting") && line.priority >= 50, page: "calendar" };
  }
  if (id.includes("music") || id.includes("lyric") || line.page === "music") {
    return { kind: "music", urgent: false, page: "music" };
  }
  if (id.includes("mail") || id.includes("message") || id.includes("qq") || id.includes("wechat") || line.page === "qq" || line.page === "messages") {
    return { kind: "unread", urgent: false, page: "qq" };
  }
  if (id.includes("timer") || line.page === "timer") {
    return { kind: "timer", urgent: line.priority >= 80, page: "timer" };
  }
  return { kind: "todo", urgent: false, page: (line.page as IslandPage | undefined) ?? "todo" };
}

function sourceKeyOf(kind: PreviewCardKind): HoverPreviewSource | null {
  if (kind === "calendar") return "meeting";
  if (kind === "plugin") return null;
  return kind;
}

function parseChips(raw: string | undefined): readonly string[] | undefined {
  if (!raw) return undefined;
  const parts = raw.split(/\s+/).filter(Boolean);
  return parts.length > 0 ? parts : undefined;
}

export function hoverCardToPreviewCard(card: IslandHoverCardContribution): PreviewCard {
  return {
    id: card.id,
    kind: card.category,
    urgent: card.urgent === true,
    page: card.page as IslandPage,
    title: card.title,
    subtitle: card.subtitle,
    badge: card.badge,
    cover: card.cover ?? null,
    chips: parseChips(card.chips),
    action: card.actionId && card.actionLabel
      ? { id: card.actionId, label: card.actionLabel, icon: card.actionIcon }
      : undefined,
    secondaryAction: card.secondaryActionId && card.secondaryActionLabel
      ? { id: card.secondaryActionId, label: card.secondaryActionLabel, icon: card.secondaryActionIcon }
      : undefined,
  };
}

export function matchHoverCardForChip(
  hoverCards: readonly IslandHoverCardContribution[],
  chipItems: readonly string[],
): PreviewCard | null {
  if (chipItems.length === 0) return null;
  const itemSet = new Set(chipItems);
  for (const card of hoverCards) {
    const chips = parseChips(card.chips);
    if (chips?.some((chip) => itemSet.has(chip))) {
      return { ...hoverCardToPreviewCard(card), contextual: true };
    }
  }
  return null;
}

export function buildPreviewCards(
  lines: readonly PreviewSourceLine[],
  options: {
    homePage: IslandPage;
    now: Date;
    locale: string;
    labels: Partial<Record<PreviewCardKind, string>>;
    hoverCards?: readonly IslandHoverCardContribution[];
    sources?: readonly HoverPreviewSource[];
    emptyAction?: HoverPreviewEmptyAction;
    todaySummaryText?: string;
    musicPlayback?: { playing: boolean; title?: string; artist?: string; cover?: string | null } | null;
    playPauseLabel?: string;
  },
): PreviewCard[] {
  const sources = options.sources ?? DEFAULT_HOVER_PREVIEW_SOURCES;
  const sourceRank = new Map<HoverPreviewSource, number>();
  sources.forEach((source, index) => {
    if (!sourceRank.has(source)) sourceRank.set(source, index);
  });
  const isAllowed = (kind: PreviewCardKind): boolean => {
    const key = sourceKeyOf(kind);
    return key === null || sourceRank.has(key);
  };
  const labelFor = (kind: PreviewCardKind): string => options.labels[kind] ?? options.labels.clock ?? "";

  const cards: PreviewCard[] = [];
  const seen = new Set<string>();

  for (const item of options.hoverCards ?? []) {
    if (!isAllowed(item.category)) continue;
    const dedupeKey = item.category === "plugin" || item.id.startsWith("plugin-surface:") ? item.id : item.category;
    if (seen.has(dedupeKey)) continue;
    seen.add(dedupeKey);
    cards.push(hoverCardToPreviewCard(item));
  }

  for (const line of lines) {
    const label = line.label?.trim();
    if (!label) continue;
    const { kind, urgent, page } = classifyLine(line);
    if (!isAllowed(kind) || seen.has(kind)) continue;
    seen.add(kind);
    cards.push({
      id: `${kind}:${line.item}`,
      kind,
      urgent,
      page,
      title: label,
      subtitle: labelFor(kind),
      action: line.action ? { id: line.action, label: labelFor(kind) } : undefined,
    });
  }

  if (options.musicPlayback?.playing && isAllowed("music") && !seen.has("music")) {
    const title = options.musicPlayback.title?.trim() || labelFor("music");
    const subtitle = options.musicPlayback.artist?.trim() || labelFor("music");
    cards.push({
      id: "music:playback",
      kind: "music",
      urgent: false,
      page: "music",
      title,
      subtitle,
      cover: options.musicPlayback.cover ?? null,
      action: options.playPauseLabel ? { id: "media.play-pause", label: options.playPauseLabel, icon: "pause" } : undefined,
    });
    seen.add("music");
  }

  if (sourceRank.has("clock") && !seen.has("clock")) {
    const clock = options.now.toLocaleTimeString(options.locale, { hour: "2-digit", minute: "2-digit", hour12: false });
    const date = options.now.toLocaleDateString(options.locale, { month: "short", day: "numeric", weekday: "short" });
    cards.push({
      id: "clock:configured",
      kind: "clock",
      urgent: false,
      page: options.homePage,
      title: clock,
      subtitle: date,
    });
    seen.add("clock");
  }

  const rankOf = (kind: PreviewCardKind): number => {
    const key = sourceKeyOf(kind);
    if (key === null) return sources.length;
    return sourceRank.get(key) ?? sources.length + 1;
  };

  const isPluginCard = (card: PreviewCard): boolean => card.kind === "plugin" || card.id.startsWith("plugin-surface:");
  cards.sort(
    (a, b) =>
      Number(isPluginCard(a)) - Number(isPluginCard(b)) ||
      Number(b.urgent) - Number(a.urgent) ||
      rankOf(a.kind) - rankOf(b.kind),
  );

  if (cards.length === 0) {
    const emptyAction = options.emptyAction ?? "clock";
    if (emptyAction === "hide") return [];
    const date = options.now.toLocaleDateString(options.locale, { month: "short", day: "numeric", weekday: "short" });
    if (emptyAction === "summary") {
      cards.push({
        id: "summary:today",
        kind: "calendar",
        urgent: false,
        page: options.homePage,
        title: date,
        subtitle: options.todaySummaryText || labelFor("clock"),
      });
    } else {
      const clock = options.now.toLocaleTimeString(options.locale, { hour: "2-digit", minute: "2-digit", hour12: false });
      cards.push({
        id: "clock:fallback",
        kind: "clock",
        urgent: false,
        page: options.homePage,
        title: clock,
        subtitle: date,
      });
    }
  }

  return cards;
}

export function pickVisibleCards(cards: readonly PreviewCard[], layout: HoverPreviewLayout = "single"): PreviewCard[] {
  if (cards.length === 0) return [];
  const urgent = cards.find((card) => card.urgent && card.kind !== "plugin" && !card.id.startsWith("plugin-surface:"));
  if (layout === "dual") {
    if (!urgent) return cards.slice(0, 2);
    const second = cards.find((card) => card.id !== urgent.id);
    return second ? [urgent, second] : [urgent];
  }
  if (urgent) return [urgent];
  return [...cards];
}
