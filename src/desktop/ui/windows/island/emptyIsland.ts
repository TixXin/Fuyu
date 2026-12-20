import type { HostConnection } from "../../features/plugin-kernel/types.ts";
import type { WelcomeKind } from "../onboarding/storage.ts";

let firstRunSession: boolean | null = null;

export function setIslandFirstRunSession(value: boolean | null) {
  firstRunSession = value;
}

export function getIslandFirstRunSession(fallback: () => boolean): boolean {
  return firstRunSession ?? fallback();
}

export type IslandHostPhase = "unknown" | "disabled" | "connecting" | "connected" | "error";

export type IslandPanelViewState = "board" | "host-error" | "empty-island" | "empty-panel";

export function deriveIslandHostState(
  raw: Pick<HostConnection, "enabled" | "port" | "token" | "node"> | null | undefined,
): { phase: IslandHostPhase; error: string | null } {
  if (!raw || typeof raw !== "object") return { phase: "unknown", error: null };
  if (!raw.enabled) return { phase: "disabled", error: null };
  if (raw.node?.state === "failed") return { phase: "error", error: raw.node.error };
  if (raw.node?.state === "downloading" || raw.node?.state === "checking") {
    return { phase: "connecting", error: null };
  }
  if (raw.port === null || raw.token === null) {
    return { phase: "error", error: null };
  }
  return { phase: "connecting", error: null };
}

export function isEmptyIslandState(options: {
  widgetCount: number;
  pageIds: readonly string[];
  homePageId: string;
  savedPanelItemCount?: number;
  installedMarketPluginCount?: number;
  hostStatus?: IslandHostPhase;
}): boolean {
  if (options.widgetCount > 0) return false;
  if ((options.savedPanelItemCount ?? 0) > 0) return false;
  if ((options.installedMarketPluginCount ?? 0) > 0) return false;
  if (options.hostStatus === "error") return false;
  return options.pageIds.every((id) => id === options.homePageId);
}

export function resolveIslandPanelView(options: {
  editing: boolean;
  panelItemCount: number;
  savedPanelItemCount: number;
  widgetCount: number;
  pageIds: readonly string[];
  homePageId: string;
  installedMarketPluginCount: number;
  hostStatus: IslandHostPhase;
  firstRun: boolean;
}): IslandPanelViewState {
  if (options.panelItemCount > 0) return "board";
  if (options.editing) return "empty-panel";
  if (options.hostStatus === "error") return "host-error";
  if (!isEmptyIslandState(options)) return "empty-panel";
  if (options.hostStatus === "connecting" && !options.firstRun) return "empty-panel";
  return "empty-island";
}

export function resolveEmptyIslandGreeting(options: {
  firstRun: boolean;
  isEmptyIsland: boolean;
  welcome: WelcomeKind | null;
  dismissed: boolean;
}): { kind: WelcomeKind } | null {
  if (options.welcome) return { kind: options.welcome };
  if (options.firstRun && options.isEmptyIsland && !options.dismissed) return { kind: "hello" };
  return null;
}

export function formatCollapsedGreeting(title: string, body: string): string {
  const left = title.trim();
  const right = body.trim();
  if (left && right) return `${left} · ${right}`;
  return left || right;
}
