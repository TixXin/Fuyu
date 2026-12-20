import { useSyncExternalStore } from "react";
import { getPluginHostConnection, type HostConnection, type HostNodeStatus } from "./api.ts";

export type IslandHostStatusPhase = "unknown" | "disabled" | "connecting" | "connected" | "error";

export interface IslandHostSnapshot {
  phase: IslandHostStatusPhase;
  node: HostNodeStatus | null;
  error: string | null;
  installedMarketPluginCount: number;
  snapshotReceived: boolean;
}

export type HostPluginSummary = {
  id?: unknown;
  kind?: unknown;
  source?: unknown;
};

const INITIAL_STATE: IslandHostSnapshot = {
  phase: "unknown",
  node: null,
  error: null,
  installedMarketPluginCount: 0,
  snapshotReceived: false,
};

let state: IslandHostSnapshot = INITIAL_STATE;
const listeners = new Set<() => void>();

function emit() {
  for (const listener of [...listeners]) listener();
}

export function countInstalledMarketPlugins(plugins: readonly HostPluginSummary[]): number {
  let count = 0;
  for (const plugin of plugins) {
    if (typeof plugin?.id !== "string" || !plugin.id) continue;
    const isMarketSource = plugin.source === "market" || plugin.source === "manual" || plugin.source === "dev" || plugin.source === "file";
    const isThirdParty = plugin.kind === "third-party";
    if (isThirdParty || isMarketSource) count += 1;
  }
  return count;
}

export function updateIslandHostConnection(raw: HostConnection | null | undefined) {
  if (!raw || typeof raw !== "object") return;
  const node = raw.node ?? null;
  let phase: IslandHostStatusPhase;
  let error: string | null = null;
  if (!raw.enabled) {
    phase = "disabled";
  } else if (node?.state === "failed") {
    phase = "error";
    error = node.error;
  } else if (node?.state === "downloading" || node?.state === "checking") {
    phase = "connecting";
  } else if (raw.port === null || raw.token === null) {
    phase = "error";
  } else {
    phase = state.phase === "connected" ? "connected" : "connecting";
  }
  setIslandHostState({ phase, node, error });
}

export function setIslandHostState(patch: Partial<IslandHostSnapshot>) {
  const next: IslandHostSnapshot = { ...state, ...patch };
  if (
    next.phase === state.phase &&
    next.error === state.error &&
    next.installedMarketPluginCount === state.installedMarketPluginCount &&
    next.snapshotReceived === state.snapshotReceived &&
    next.node === state.node
  ) {
    return;
  }
  state = next;
  emit();
}

export function updateIslandHostPlugins(plugins: readonly HostPluginSummary[]) {
  setIslandHostState({
    installedMarketPluginCount: countInstalledMarketPlugins(plugins),
    snapshotReceived: true,
  });
}

export function resetIslandHostState() {
  state = INITIAL_STATE;
  emit();
}

export async function refreshIslandHostConnection(): Promise<void> {
  try {
    const raw = await getPluginHostConnection();
    updateIslandHostConnection(raw);
  } catch {
    return;
  }
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function islandHostState(): IslandHostSnapshot {
  return state;
}

export function useIslandHostState(): IslandHostSnapshot {
  return useSyncExternalStore(subscribe, islandHostState, islandHostState);
}
