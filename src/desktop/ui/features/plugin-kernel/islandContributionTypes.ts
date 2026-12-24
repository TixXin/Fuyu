export type IslandLineContribution = {
  kind: "line";
  item: string;
  priority: number;
  measure?: string;
  extra?: number;
  page?: string;
  lead?: boolean;
  handle?: boolean;
  label?: string;
  center?: boolean;
  shareable?: boolean;
  drop?: boolean;
  always?: boolean;
  bare?: boolean;
  reserve?: boolean;
  action?: string;
  interjection?: boolean;
  sticky?: boolean;
};

export type IslandTrailContribution = { kind: "trail"; item: string };
export type IslandAlertContribution = { kind: "alert"; item: string };
export type IslandNoticeContribution = { kind: "notice"; item: string; measure?: string; grow?: IslandSummaryGrow };
export type IslandPreviewContribution = { kind: "preview"; item: string; key?: string; label?: string; hot?: string; action?: string; open?: string; iconsOnly?: boolean };
export type IslandSummaryGrow = { width: number; height: number };
export type IslandSummaryContribution = { kind: "summary"; item: string; grow?: IslandSummaryGrow };
export type IslandRevealContribution = { kind: "reveal"; reveal?: "always" | "allowed"; pauseIdle?: boolean; pauseHover?: boolean; plugin?: string };
export type IslandHoldContribution = { kind: "hold"; reason: string; recall?: boolean };
export type IslandSideContribution = { kind: "side"; item: string; height: number; grow?: boolean };
export type IslandStatusContribution = { kind: "status"; state: string; label: string; priority?: number; plugin?: string; blink?: boolean };
export type IslandPopupContribution = { kind: "popup"; page: string; height?: number; width?: number; resizable?: boolean; expanded?: boolean; saving?: number; open?: boolean; wide?: boolean; urgent?: boolean; request?: boolean; label?: string; icon?: "music" | "bell"; iconUrl?: string };
export type IslandTintSource = "cover" | "surface";
export type IslandStyleContribution = {
  kind: "style";
  vars?: Readonly<Record<string, string>>;
  className?: string;
  tint?: string;
  tintStrength?: number;
  tintSource?: IslandTintSource;
};
export type IslandBusyContribution = { kind: "busy" };
export type IslandHintContribution = { kind: "hint"; key: string };
export type IslandPageContribution = { kind: "page"; page: string; enabled: boolean };
export type IslandBadgeTone = "accent" | "success" | "warning" | "danger" | "info";
export type IslandBadgeContribution = {
  kind: "badge";
  target: string;
  label: string;
  action?: string;
  text?: string;
  tone?: IslandBadgeTone;
};
export type IslandGlowContribution = { kind: "glow"; color: string; priority: number; reason: string; pulse?: boolean };
export type IslandPlaybackContribution = { kind: "playback"; startedAt: number; durationMs: number };
export type IslandHoverCardCategory = "agent" | "music" | "meeting" | "todo" | "unread" | "timer" | "plugin";
export type IslandHoverCardActionIcon = "play" | "pause" | "next" | "open";
export type IslandHoverCardContribution = {
  kind: "hoverCard"; id: string; category: IslandHoverCardCategory; priority: number; urgent?: boolean;
  page: string; title: string; subtitle: string; badge?: string; cover?: string | null; chips?: string;
  actionId?: string; actionLabel?: string; actionIcon?: IslandHoverCardActionIcon;
  secondaryActionId?: string; secondaryActionLabel?: string; secondaryActionIcon?: IslandHoverCardActionIcon;
};
export type IslandGlow = Omit<IslandGlowContribution, "kind">;
export type IslandPlayback = Omit<IslandPlaybackContribution, "kind">;

export type IslandContribution =
  | IslandLineContribution
  | IslandTrailContribution
  | IslandAlertContribution
  | IslandNoticeContribution
  | IslandPreviewContribution
  | IslandSummaryContribution
  | IslandRevealContribution
  | IslandHoldContribution
  | IslandSideContribution
  | IslandStatusContribution
  | IslandPopupContribution
  | IslandStyleContribution
  | IslandBusyContribution
  | IslandHintContribution
  | IslandPageContribution
  | IslandBadgeContribution
  | IslandGlowContribution
  | IslandPlaybackContribution
  | IslandHoverCardContribution;

export type IslandContributedStyle = {
  vars: Readonly<Record<string, string>>;
  classNames: readonly string[];
  tint: string | null;
  tintStrength?: number;
  tintSource?: IslandTintSource;
};

export type IslandContributed = {
  lines: readonly IslandLineContribution[];
  trails: readonly string[];
  alerts: ReadonlySet<string>;
  notices: ReadonlyMap<string, IslandNoticeContribution>;
  preview: IslandPreviewContribution | null;
  summary: string | null;
  summaryGrow: IslandSummaryGrow | null;
  reveal: { always: boolean; allowed: boolean; pauseIdle: boolean; pauseHover: boolean };
  revealPlugin: { always: string | null; allowed: string | null };
  hold: boolean;
  holdRecall: boolean;
  side: ReadonlyMap<string, IslandSideContribution>;
  status: IslandStatusContribution | null;
  popups: ReadonlyMap<string, IslandPopupContribution>;
  style: IslandContributedStyle;
  busy: boolean;
  hints: ReadonlySet<string>;
  pages: Readonly<Record<string, boolean>>;
  badges: ReadonlyMap<string, IslandBadgeContribution>;
  glow: IslandGlow | null;
  playback: IslandPlayback | null;
  hoverCards: readonly IslandHoverCardContribution[];
  settled: boolean;
};

export const INTERNAL_COORDINATION_KINDS = Object.freeze(["busy", "hint", "page"] as const);

export const GLOW_PRIORITY = {
  camera: 90,
  microphone: 80,
  agentWaiting: 70,
  message: 60,
  agentDone: 50,
} as const;

export const ISLAND_SIDE_ROW_HEIGHT = 28;
export const ISLAND_SIDE_COVER_HEIGHT = 40;

export const LINE_PRIORITY = {
  peek: 70,
  screenshotPeek: 69,
  meeting: 60,
  activityWaiting: 52,
  agentInterjection: 50,
  lyricsFirst: 45,
  agentTitle: 40,
  lyrics: 35,
  activity: 30,
  todoTitle: 20,
  todoCount: 10,
} as const;

export interface IslandContributionStore {
  set(owner: string, id: string, list: readonly IslandContribution[]): void;
  remove(owner: string, id: string): void;
  setDisabledOwners(owners: Iterable<string>): void;
  settle(): void;
  subscribe(listener: () => void): () => void;
  snapshot(): IslandContributed;
  byOwner(): Readonly<Record<string, readonly IslandContribution[]>>;
}
