export interface ActivePluginReveal {
  plugin: string;
  mode: "always" | "allowed";
  requestedAt: number;
  expiresAt: number;
}

export interface ActivePluginPageRequestEntry {
  plugin: string;
  page: string;
  updatedAt: number;
}

export const REVEAL_DISMISS_WINDOW_MS = 30_000;
const MAX_DISMISSED_KEYS = 32;

function appendDismissedKey(current: ReadonlySet<string>, key: string): Set<string> {
  if (current.has(key)) return new Set(current);
  return new Set([...current, key].slice(-MAX_DISMISSED_KEYS));
}

export interface PluginRevealDismissTracker {
  recordRevealActivated: (plugin: string, now?: number) => void;
  clearForPlugin: (plugin: string) => void;
  onTucked: () => void;
  consumeManualTuck: (lastActive: ActivePluginReveal | null, now?: number) => string | null;
  dismissedRevealKeys: () => ReadonlySet<string>;
  isRevealSuppressed: (plugin: string) => boolean;
  releaseSuppression: () => void;
}

export interface PluginPageRequestDismissTracker {
  markOpened: (request: ActivePluginPageRequestEntry) => boolean;
  syncView: (
    mode: string | undefined,
    page: string | undefined,
    currentRequest: ActivePluginPageRequestEntry | null,
  ) => ActivePluginPageRequestEntry | null;
  dismissedKeys: () => ReadonlySet<string>;
  activeKey: () => string | null;
}

export function revealKeyOf(reveal: Pick<ActivePluginReveal, "plugin" | "requestedAt">): string {
  return `${reveal.plugin}:${reveal.requestedAt}`;
}

export function pageRequestKeyOf(request: Pick<ActivePluginPageRequestEntry, "plugin" | "updatedAt">): string {
  return `${request.plugin}:${request.updatedAt}`;
}

export function createPluginRevealDismissTracker(): PluginRevealDismissTracker {
  let activatedPlugin: string | null = null;
  let activatedAt = 0;
  let suppressed: string | null = null;
  let dismissed = new Set<string>();

  return {
    recordRevealActivated(plugin, now = Date.now()) {
      if (!plugin) return;
      activatedPlugin = plugin;
      activatedAt = now;
    },
    clearForPlugin(plugin) {
      if (activatedPlugin === plugin) {
        activatedPlugin = null;
        activatedAt = 0;
      }
    },
    onTucked() {
      activatedPlugin = null;
      activatedAt = 0;
    },
    consumeManualTuck(lastActive, now = Date.now()) {
      const plugin = activatedPlugin;
      const since = activatedAt;
      activatedPlugin = null;
      activatedAt = 0;
      if (!plugin || !lastActive || lastActive.plugin !== plugin) return null;
      if (now - since > REVEAL_DISMISS_WINDOW_MS) return null;
      const key = revealKeyOf(lastActive);
      suppressed = plugin;
      if (dismissed.has(key)) return null;
      dismissed = appendDismissedKey(dismissed, key);
      return plugin;
    },
    dismissedRevealKeys: () => dismissed,
    isRevealSuppressed: (plugin) => suppressed === plugin,
    releaseSuppression() {
      suppressed = null;
    },
  };
}

export function createPluginPageRequestDismissTracker(): PluginPageRequestDismissTracker {
  let active: (ActivePluginPageRequestEntry & { key: string; landed: boolean }) | null = null;
  let dismissed = new Set<string>();

  return {
    markOpened(request) {
      const key = pageRequestKeyOf(request);
      if (dismissed.has(key) || active?.key === key) return false;
      active = { key, plugin: request.plugin, page: request.page, updatedAt: request.updatedAt, landed: false };
      return true;
    },
    syncView(mode, page, currentRequest) {
      if (!currentRequest) {
        active = null;
        return null;
      }
      if (!active || active.key !== pageRequestKeyOf(currentRequest)) return null;
      if (mode === "expanded" && page === active.page) {
        active.landed = true;
        return null;
      }
      if (!active.landed) return null;
      const target: ActivePluginPageRequestEntry = {
        plugin: active.plugin,
        page: active.page,
        updatedAt: active.updatedAt,
      };
      const key = active.key;
      active = null;
      if (dismissed.has(key)) return null;
      dismissed = appendDismissedKey(dismissed, key);
      return target;
    },
    dismissedKeys: () => dismissed,
    activeKey: () => active?.key ?? null,
  };
}

const defaultTracker = createPluginRevealDismissTracker();
const listeners = new Set<() => void>();

export function recordPluginRevealActivated(plugin: string, now = Date.now()): void {
  defaultTracker.recordRevealActivated(plugin, now);
}

export function clearPluginRevealActivated(plugin: string): void {
  defaultTracker.clearForPlugin(plugin);
}

export function notifyIslandTucked(): void {
  defaultTracker.onTucked();
}

export function consumeManualTuckDismiss(lastActive: ActivePluginReveal | null, now = Date.now()): string | null {
  return defaultTracker.consumeManualTuck(lastActive, now);
}

export function dismissedPluginRevealKeys(): ReadonlySet<string> {
  return defaultTracker.dismissedRevealKeys();
}

export function isPluginRevealSuppressed(plugin: string): boolean {
  return defaultTracker.isRevealSuppressed(plugin);
}

export function releasePluginRevealSuppression(): void {
  defaultTracker.releaseSuppression();
}

export function notifyIslandManualTuck(): void {
  for (const listener of [...listeners]) listener();
}

export function subscribeIslandManualTuck(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
