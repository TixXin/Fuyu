import type {
  IslandBadgeContribution,
  IslandContributed,
  IslandContribution,
  IslandContributionStore,
  IslandGlow,
  IslandHoverCardContribution,
  IslandLineContribution,
  IslandNoticeContribution,
  IslandPlayback,
  IslandPopupContribution,
  IslandPreviewContribution,
  IslandSideContribution,
  IslandStatusContribution,
  IslandSummaryGrow,
  IslandTintSource,
} from "./islandContributionTypes.ts";

export * from "./islandContributionTypes.ts";

type Entry = { owner: string; id: string; seq: number; list: readonly IslandContribution[]; key: string };

function sameRecord<T extends Record<string, unknown>>(a: T, b: T): boolean {
  const keysA = Object.keys(a);
  const keysB = Object.keys(b);
  return keysA.length === keysB.length && keysA.every((key) => Object.prototype.hasOwnProperty.call(b, key) && Object.is(a[key], b[key]));
}

function sameArray<T>(a: readonly T[], b: readonly T[], eq: (x: T, y: T) => boolean = Object.is): boolean {
  return a.length === b.length && a.every((item, index) => eq(item, b[index]));
}

function sameSet<T>(a: ReadonlySet<T>, b: ReadonlySet<T>): boolean {
  if (a.size !== b.size) return false;
  for (const item of a) if (!b.has(item)) return false;
  return true;
}

function sameMap<K, V extends Record<string, unknown>>(a: ReadonlyMap<K, V>, b: ReadonlyMap<K, V>): boolean {
  if (a.size !== b.size) return false;
  for (const [key, value] of a) {
    const other = b.get(key);
    if (!other || !sameRecord(value, other)) return false;
  }
  return true;
}

export function aggregateContributions(
  lists: readonly (readonly IslandContribution[])[],
  settled: boolean,
  prev: IslandContributed | null = null,
): IslandContributed {
  const lines: IslandLineContribution[] = [];
  const trails: string[] = [];
  const alerts = new Set<string>();
  const hints = new Set<string>();
  const notices = new Map<string, IslandNoticeContribution>();
  const side = new Map<string, IslandSideContribution>();
  const popups = new Map<string, IslandPopupContribution>();
  const badges = new Map<string, IslandBadgeContribution>();
  const pages: Record<string, boolean> = {};
  const vars: Record<string, string> = {};
  const classNames: string[] = [];
  const reveal = { always: false, allowed: false, pauseIdle: false, pauseHover: false };
  const revealPlugin = { always: null as string | null, allowed: null as string | null };
  let builtinAlways = false;
  let builtinAllowed = false;
  let hold = false;
  let holdRecall = false;
  let busy = false;
  let preview: IslandPreviewContribution | null = null;
  let summary: string | null = null;
  let summaryGrow: IslandSummaryGrow | null = null;
  let status: IslandStatusContribution | null = null;
  let builtinTint: string | null = null;
  let builtinTintStrength: number | undefined;
  let builtinTintSource: IslandTintSource | undefined;
  let surfaceTint: string | null = null;
  let surfaceTintStrength: number | undefined;
  let glow: IslandGlow | null = null;
  let playback: IslandPlayback | null = null;
  const hoverCards: IslandHoverCardContribution[] = [];
  for (const list of lists) {
    for (const item of list) {
      switch (item.kind) {
        case "line": lines.push(item); break;
        case "trail": trails.push(item.item); break;
        case "alert": alerts.add(item.item); break;
        case "notice": notices.set(item.item, item); break;
        case "preview": preview ??= item; break;
        case "summary":
          if (summary === null) {
            summary = item.item;
            summaryGrow = item.grow ?? null;
          }
          break;
        case "reveal":
          if (item.reveal === "always") {
            reveal.always = true;
            if (item.plugin) { if (!builtinAlways) revealPlugin.always ??= item.plugin; }
            else { builtinAlways = true; revealPlugin.always = null; }
          }
          if (item.reveal === "allowed") {
            reveal.allowed = true;
            if (item.plugin) { if (!builtinAllowed) revealPlugin.allowed ??= item.plugin; }
            else { builtinAllowed = true; revealPlugin.allowed = null; }
          }
          if (item.pauseIdle) reveal.pauseIdle = true;
          if (item.pauseHover) reveal.pauseHover = true;
          break;
        case "hold": hold = true; if (item.recall !== false) holdRecall = true; break;
        case "side": side.set(item.item, item); break;
        case "status": status ??= item; break;
        case "popup": popups.set(item.page, item); break;
        case "style":
          Object.assign(vars, item.vars);
          if (item.className) classNames.push(item.className);
          if (item.tint) {
            if (item.tintSource === "surface") {
              if (surfaceTint === null) {
                surfaceTint = item.tint;
                if (typeof item.tintStrength === "number") surfaceTintStrength = item.tintStrength;
              }
            } else if (builtinTint === null) {
              builtinTint = item.tint;
              if (typeof item.tintStrength === "number") builtinTintStrength = item.tintStrength;
              if (item.tintSource) builtinTintSource = item.tintSource;
            }
          }
          break;
        case "busy": busy = true; break;
        case "hint": hints.add(item.key); break;
        case "page": pages[item.page] = item.enabled; break;
        case "badge": if (!badges.has(item.target)) badges.set(item.target, item); break;
        case "glow":
          if (!glow || item.priority > glow.priority) glow = { color: item.color, priority: item.priority, reason: item.reason, ...(item.pulse && { pulse: true }) };
          break;
        case "playback": playback ??= { startedAt: item.startedAt, durationMs: item.durationMs }; break;
        case "hoverCard": hoverCards.push(item); break;
      }
    }
  }
  lines.sort((a, b) => b.priority - a.priority);
  hoverCards.sort((a, b) => Number(a.category === "plugin") - Number(b.category === "plugin") || Number(Boolean(b.urgent)) - Number(Boolean(a.urgent)) || b.priority - a.priority);

  if (
    !busy &&
    (preview !== null ||
      notices.size > 0 ||
      alerts.size > 0 ||
      reveal.always ||
      reveal.allowed ||
      lines.some((line) => line.drop === true) ||
      status?.state === "waiting")
  ) {
    busy = true;
  }
  if (trails.length > 0) hints.add("surface.trail");
  if (side.size > 0) hints.add("surface.side");
  for (const target of badges.keys()) {
    if (target !== "settings") {
      hints.add("surface.badge");
      break;
    }
  }
  const tint = builtinTint ?? surfaceTint;
  const tintStrength = builtinTint !== null ? builtinTintStrength : surfaceTintStrength;
  const tintSource: IslandTintSource | undefined =
    builtinTint !== null ? builtinTintSource : surfaceTint !== null ? "surface" : undefined;
  if (tint !== null) hints.add("surface.tint");

  const buildStyle = (
    nextVars: Readonly<Record<string, string>>,
    nextClassNames: readonly string[],
  ) => ({
    vars: nextVars,
    classNames: nextClassNames,
    tint,
    ...(tintStrength !== undefined ? { tintStrength } : {}),
    ...(tintSource !== undefined ? { tintSource } : {}),
  });

  if (!prev) {
    return {
      lines,
      trails,
      alerts,
      notices,
      preview,
      summary,
      summaryGrow,
      reveal,
      revealPlugin,
      hold,
      holdRecall,
      side,
      status,
      popups,
      style: buildStyle(vars, classNames),
      busy,
      hints,
      pages,
      badges,
      glow,
      playback,
      hoverCards,
      settled,
    };
  }
  const nextLines = sameArray(lines, prev.lines, sameRecord) ? prev.lines : lines;
  const nextTrails = sameArray(trails, prev.trails) ? prev.trails : trails;
  const nextAlerts = sameSet(alerts, prev.alerts) ? prev.alerts : alerts;
  const nextHints = sameSet(hints, prev.hints) ? prev.hints : hints;
  const nextNotices = sameMap(notices, prev.notices) ? prev.notices : notices;
  const nextSide = sameMap(side, prev.side) ? prev.side : side;
  const nextPopups = sameMap(popups, prev.popups) ? prev.popups : popups;
  const nextBadges = sameMap(badges, prev.badges) ? prev.badges : badges;
  const nextPages = sameRecord(pages, prev.pages) ? prev.pages : pages;
  const nextReveal = sameRecord(reveal, prev.reveal) ? prev.reveal : reveal;
  const nextRevealPlugin = sameRecord(revealPlugin, prev.revealPlugin) ? prev.revealPlugin : revealPlugin;
  const nextPreview = preview && prev.preview && sameRecord(preview, prev.preview) ? prev.preview : preview;
  const nextSummaryGrow = summaryGrow && prev.summaryGrow && sameRecord(summaryGrow, prev.summaryGrow) ? prev.summaryGrow : summaryGrow;
  const nextStatus = status && prev.status && sameRecord(status, prev.status) ? prev.status : status;
  const nextGlow = glow && prev.glow && sameRecord(glow, prev.glow) ? prev.glow : glow;
  const nextPlayback = playback && prev.playback && sameRecord(playback, prev.playback) ? prev.playback : playback;
  const nextHoverCards = sameArray(hoverCards, prev.hoverCards, sameRecord) ? prev.hoverCards : hoverCards;
  const nextVars = sameRecord(vars, prev.style.vars) ? prev.style.vars : vars;
  const nextClassNames = sameArray(classNames, prev.style.classNames) ? prev.style.classNames : classNames;
  const nextStyle =
    nextVars === prev.style.vars &&
    nextClassNames === prev.style.classNames &&
    tint === prev.style.tint &&
    tintStrength === prev.style.tintStrength &&
    tintSource === prev.style.tintSource
      ? prev.style
      : buildStyle(nextVars, nextClassNames);
  const next: IslandContributed = {
    lines: nextLines,
    trails: nextTrails,
    alerts: nextAlerts,
    notices: nextNotices,
    preview: nextPreview,
    summary,
    summaryGrow: nextSummaryGrow,
    reveal: nextReveal,
    revealPlugin: nextRevealPlugin,
    hold,
    holdRecall,
    side: nextSide,
    status: nextStatus,
    popups: nextPopups,
    style: nextStyle,
    busy,
    hints: nextHints,
    pages: nextPages,
    badges: nextBadges,
    glow: nextGlow,
    playback: nextPlayback,
    hoverCards: nextHoverCards,
    settled,
  };
  return sameRecord(next, prev) ? prev : next;
}

export function selectContributed<T = IslandContributed>(
  state: IslandContributed,
  prev: { state: IslandContributed; value: T } | null,
  selector?: (state: IslandContributed) => T,
  isEqual: (a: T, b: T) => boolean = Object.is,
): { state: IslandContributed; value: T } {
  if (!selector) {
    const value = state as unknown as T;
    return prev && prev.state === state ? prev : { state, value };
  }
  const next = selector(state);
  if (prev && isEqual(prev.value, next)) {
    return prev.state === state ? prev : { state, value: prev.value };
  }
  return { state, value: next };
}

export function topLine(lines: readonly IslandLineContribution[]): IslandLineContribution | null {
  return lines[0] ?? null;
}

export function lineBelow(lines: readonly IslandLineContribution[], priority: number): IslandLineContribution | null {
  return lines.find((line) => line.priority < priority) ?? null;
}

export function visibleLines(lines: readonly IslandLineContribution[], barText: boolean): readonly IslandLineContribution[] {
  return barText ? lines : lines.filter((line) => line.always === true);
}

export function shownLine(lines: readonly IslandLineContribution[]): IslandLineContribution | null {
  return lines.find((line) => line.reserve !== true) ?? null;
}

export function measuredLine(lines: readonly IslandLineContribution[]): IslandLineContribution | null {
  return lines.find((line) => line.measure !== undefined) ?? null;
}

export function noticeMeasure(notices: ReadonlyMap<string, IslandNoticeContribution>): string | null {
  for (const notice of notices.values()) if (notice.measure) return notice.measure;
  return null;
}

export function labelLine(lines: readonly IslandLineContribution[]): IslandLineContribution | null {
  return lines.find((line) => line.label !== undefined && line.drop !== true) ?? null;
}

export function leadLine(lines: readonly IslandLineContribution[], { reserved = false }: { reserved?: boolean } = {}): IslandLineContribution | null {
  return lines.find((line) => line.lead === true && (reserved || line.reserve !== true)) ?? null;
}

export function urgentPopupPage(popups: ReadonlyMap<string, IslandPopupContribution>): string | null {
  for (const entry of popups.values()) {
    if (entry.urgent === true) return entry.page;
  }
  return null;
}

export function createIslandContributions(): IslandContributionStore {
  const entries = new Map<string, Entry>();
  const listeners = new Set<() => void>();
  let off = new Set<string>();
  let seq = 0;
  let settled = false;
  let last: IslandContributed | null = null;
  let cached: IslandContributed | null = null;

  const live = () => [...entries.values()].filter((entry) => !off.has(entry.owner)).sort((a, b) => a.seq - b.seq);
  const changed = () => {
    cached = null;
    for (const listener of listeners) listener();
  };

  return {
    set(owner, id, list) {
      const at = `${owner}\n${id}`;
      const key = JSON.stringify(list);
      const before = entries.get(at);
      if (before?.key === key) return;
      entries.set(at, { owner, id, seq: before?.seq ?? ++seq, list, key });
      changed();
    },
    remove(owner, id) {
      if (entries.delete(`${owner}\n${id}`)) changed();
    },
    setDisabledOwners(owners) {
      const next = new Set(owners);
      if (next.size === off.size && [...next].every((owner) => off.has(owner))) return;
      off = next;
      changed();
    },
    settle() {
      if (settled) return;
      settled = true;
      changed();
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    snapshot() {
      if (!cached) {
        cached = aggregateContributions(live().map((entry) => entry.list), settled, last);
        last = cached;
      }
      return cached;
    },
    byOwner() {
      const out: Record<string, IslandContribution[]> = {};
      for (const entry of entries.values()) (out[entry.owner] ??= []).push(...entry.list);
      return out;
    },
  };
}
