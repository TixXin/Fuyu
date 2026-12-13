export interface PluginSurfacePref {
  surface: boolean;
  glow: boolean;
  reveal: boolean;
}

export interface PluginSurfacePrefsState {
  allowReveal: boolean;
  plugins: Readonly<Record<string, Partial<PluginSurfacePref>>>;
  seen: readonly string[];
}

export const DEFAULT_PLUGIN_SURFACE_PREF: Readonly<PluginSurfacePref> = Object.freeze({
  surface: true,
  glow: true,
  reveal: false,
});

export const DEFAULT_PLUGIN_SURFACE_PREFS_STATE: Readonly<PluginSurfacePrefsState> = Object.freeze({
  allowReveal: true,
  plugins: Object.freeze({}),
  seen: Object.freeze([]),
});

export const SURFACE_SEEN_LIMIT = 64;

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function normalizePluginSurfacePrefs(raw: unknown): PluginSurfacePrefsState {
  if (!isRecord(raw)) return { allowReveal: true, plugins: {}, seen: [] };
  const allowReveal = typeof raw.allowReveal === "boolean" ? raw.allowReveal : true;
  const plugins: Record<string, Partial<PluginSurfacePref>> = {};
  if (isRecord(raw.plugins)) {
    for (const [key, value] of Object.entries(raw.plugins)) {
      const id = key.trim();
      if (!id || !isRecord(value)) continue;
      const entry: Partial<PluginSurfacePref> = {};
      if (typeof value.surface === "boolean") entry.surface = value.surface;
      if (typeof value.glow === "boolean") entry.glow = value.glow;
      if (typeof value.reveal === "boolean") entry.reveal = value.reveal;
      if (Object.keys(entry).length > 0) plugins[id] = entry;
    }
  }
  const seen: string[] = [];
  if (Array.isArray(raw.seen)) {
    for (const item of raw.seen) {
      if (typeof item !== "string") continue;
      const id = item.trim();
      if (id && !seen.includes(id)) seen.push(id);
    }
  }
  return { allowReveal, plugins, seen: seen.slice(-SURFACE_SEEN_LIMIT) };
}

export function resolvedPluginSurfacePref(state: PluginSurfacePrefsState, pluginId: string): PluginSurfacePref {
  const override = state.plugins[pluginId];
  return {
    surface: override?.surface ?? DEFAULT_PLUGIN_SURFACE_PREF.surface,
    glow: override?.glow ?? DEFAULT_PLUGIN_SURFACE_PREF.glow,
    reveal: state.allowReveal && (override?.reveal ?? DEFAULT_PLUGIN_SURFACE_PREF.reveal),
  };
}

export function withPluginSurfacePref(
  state: PluginSurfacePrefsState,
  pluginId: string,
  patch: Partial<PluginSurfacePref>,
): PluginSurfacePrefsState {
  const id = pluginId.trim();
  if (!id) return state;
  const current = state.plugins[id] ?? {};
  const merged: PluginSurfacePref = {
    surface: patch.surface ?? current.surface ?? DEFAULT_PLUGIN_SURFACE_PREF.surface,
    glow: patch.glow ?? current.glow ?? DEFAULT_PLUGIN_SURFACE_PREF.glow,
    reveal: patch.reveal ?? current.reveal ?? DEFAULT_PLUGIN_SURFACE_PREF.reveal,
  };
  const nextPlugins: Record<string, Partial<PluginSurfacePref>> = { ...state.plugins };
  const isDefault =
    merged.surface === DEFAULT_PLUGIN_SURFACE_PREF.surface &&
    merged.glow === DEFAULT_PLUGIN_SURFACE_PREF.glow &&
    merged.reveal === DEFAULT_PLUGIN_SURFACE_PREF.reveal;
  if (isDefault) delete nextPlugins[id];
  else nextPlugins[id] = merged;
  return { ...state, plugins: nextPlugins };
}

export function withGlobalSurfaceReveal(state: PluginSurfacePrefsState, allowReveal: boolean): PluginSurfacePrefsState {
  return state.allowReveal === allowReveal ? state : { ...state, allowReveal };
}

export function withSeenSurfacePlugin(
  state: PluginSurfacePrefsState,
  pluginId: string,
  limit = SURFACE_SEEN_LIMIT,
): PluginSurfacePrefsState | null {
  const id = pluginId.trim();
  if (!id || state.seen.includes(id)) return null;
  return { ...state, seen: [...state.seen, id].slice(-limit) };
}

export function surfacePolicyOf(state: PluginSurfacePrefsState): {
  allowReveal: boolean;
  defaultReveal: boolean;
  plugins: Record<string, Partial<PluginSurfacePref>>;
} {
  return {
    allowReveal: state.allowReveal,
    defaultReveal: DEFAULT_PLUGIN_SURFACE_PREF.reveal,
    plugins: { ...state.plugins },
  };
}
