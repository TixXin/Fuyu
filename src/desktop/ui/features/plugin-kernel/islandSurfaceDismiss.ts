export interface ActivePluginReveal {
  plugin: string;
  mode: "always" | "allowed";
  requestedAt: number;
  expiresAt: number;
}

export interface PluginRevealDismissTracker {
  recordRevealActivated: (plugin: string, now?: number) => void;
  clearForPlugin: (plugin: string) => void;
  onTucked: () => void;
  consumeManualTuck: (active: ActivePluginReveal | null, now?: number) => string | null;
}

export function createPluginRevealDismissTracker(): PluginRevealDismissTracker {
  let activatedPlugin: string | null = null;
  let activatedAt = 0;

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
    consumeManualTuck(active, now = Date.now()) {
      const plugin = activatedPlugin;
      const since = activatedAt;
      activatedPlugin = null;
      activatedAt = 0;
      if (!plugin || !active || active.plugin !== plugin) return null;
      if (active.expiresAt <= now || since > active.expiresAt) return null;
      return plugin;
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

export function consumeManualTuckDismiss(active: ActivePluginReveal | null, now = Date.now()): string | null {
  return defaultTracker.consumeManualTuck(active, now);
}

export function notifyIslandManualTuck(): void {
  for (const listener of [...listeners]) listener();
}

export function subscribeIslandManualTuck(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
