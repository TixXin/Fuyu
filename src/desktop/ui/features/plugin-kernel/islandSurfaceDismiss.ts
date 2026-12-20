export interface ActivePluginReveal {
  plugin: string;
  mode: "always" | "allowed";
  requestedAt: number;
  expiresAt: number;
}

export const REVEAL_DISMISS_WINDOW_MS = 30_000;
const MAX_DISMISSED_REVEALS = 32;

export interface PluginRevealDismissTracker {
  recordRevealActivated: (plugin: string, now?: number) => void;
  clearForPlugin: (plugin: string) => void;
  onTucked: () => void;
  consumeManualTuck: (lastActive: ActivePluginReveal | null, now?: number) => string | null;
  dismissedRevealKeys: () => ReadonlySet<string>;
  isRevealSuppressed: (plugin: string) => boolean;
  releaseSuppression: () => void;
}

export function revealKeyOf(reveal: Pick<ActivePluginReveal, "plugin" | "requestedAt">): string {
  return `${reveal.plugin}:${reveal.requestedAt}`;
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
      dismissed = new Set([...dismissed, key].slice(-MAX_DISMISSED_REVEALS));
      return plugin;
    },
    dismissedRevealKeys: () => dismissed,
    isRevealSuppressed: (plugin) => suppressed === plugin,
    releaseSuppression() {
      suppressed = null;
    },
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
