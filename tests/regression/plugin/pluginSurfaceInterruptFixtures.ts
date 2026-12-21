import {
  commandsV1,
  islandSurfaceV1,
  type IslandSurfaceFeedbackInput,
  type IslandSurfacePluginState,
  type IslandSurfaceSnapshot,
} from "@fuyu/plugin-services";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";

export function basePluginEntry(
  plugin: string,
  patch: Partial<IslandSurfacePluginState>,
): IslandSurfacePluginState {
  return {
    plugin,
    line: null,
    glow: null,
    progress: null,
    hoverCard: null,
    reveal: null,
    hold: null,
    banner: null,
    wings: null,
    pageRequest: null,
    status: null,
    demotion: null,
    ...patch,
  };
}

export function createInterruptMockHost() {
  let currentSnapshot: IslandSurfaceSnapshot = { plugins: [], demotions: {}, dnd: false, at: Date.now() };
  const feedbackLog: IslandSurfaceFeedbackInput[] = [];
  const commandLog: Array<{ plugin: string; command: string }> = [];

  const surfaceProvider = windowServices.provide(islandSurfaceV1, {
    setLine: () => ({ accepted: true as const, lane: "active" as const, priority: 32, text: "", expiresAt: null }),
    setGlow: () => ({ accepted: true }),
    setProgress: () => ({ accepted: true as const, expiresAt: null }),
    setHoverCard: () => ({ accepted: true as const, expiresAt: null, urgent: false }),
    setHold: () => ({ accepted: true }),
    requestReveal: () => ({ accepted: true }),
    setTrail: () => ({ accepted: true }),
    setSideRow: () => ({ accepted: true }),
    setBadge: () => ({ accepted: true }),
    setTint: () => ({ accepted: true }),
    showBanner: () => ({ accepted: true }),
    flashWings: () => ({ accepted: true }),
    requestPage: () => ({ accepted: true }),
    setStatus: () => ({ accepted: true }),
    clear: () => ({ cleared: true as const }),
    snapshot: () => currentSnapshot,
    setPolicy: () => ({ ok: true as const }),
    reportFeedback: (params) => {
      feedbackLog.push(params);
      return { ok: true as const, demoted: false, demotion: null };
    },
    restorePlugin: () => ({ ok: true as const, restored: true }),
  });

  windowServices.provide(commandsV1, {
    list: () => ({ items: [] }),
    run: (params) => {
      commandLog.push({ plugin: params.plugin, command: params.command });
      return { ok: true };
    },
    setKeybinding: () => ({ items: [] }),
    view: () => ({ viewId: "v1", view: { type: "list" as const, sections: [] } }),
    action: () => ({}),
    closeView: () => ({ closed: true }),
  });

  return {
    feedbackLog,
    commandLog,
    publish(next: IslandSurfaceSnapshot) {
      currentSnapshot = next;
      surfaceProvider.emit("changed", next);
    },
  };
}
