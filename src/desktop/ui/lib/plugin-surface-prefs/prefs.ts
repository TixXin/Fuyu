export interface PluginSurfacePref {
  surface: boolean;
  glow: boolean;
  reveal: boolean;
  hold: boolean;
  elevated: boolean;
  forceReveal: boolean;
  urgentPage: boolean;
  status: boolean;
}

export interface PluginSurfaceDemotion {
  reason: "consecutive-dismissals";
  at: number;
  count: number;
}

export interface PluginSurfacePrefsState {
  allowReveal: boolean;
  plugins: Readonly<Record<string, Partial<PluginSurfacePref>>>;
  demotions: Readonly<Record<string, PluginSurfaceDemotion>>;
  restoredAt: Readonly<Record<string, number>>;
  seen: readonly string[];
}

export const DEFAULT_PLUGIN_SURFACE_PREF: Readonly<PluginSurfacePref> = Object.freeze({
  surface: true,
  glow: true,
  reveal: false,
  hold: true,
  elevated: false,
  forceReveal: false,
  urgentPage: false,
  status: false,
});

export const DEFAULT_PLUGIN_SURFACE_PREFS_STATE: Readonly<PluginSurfacePrefsState> = Object.freeze({
  allowReveal: true,
  plugins: Object.freeze({}),
  demotions: Object.freeze({}),
  restoredAt: Object.freeze({}),
  seen: Object.freeze([]),
});

export const SURFACE_SEEN_LIMIT = 64;

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function normalizeDemotion(raw: unknown): PluginSurfaceDemotion | null {
  if (!isRecord(raw) || raw.reason !== "consecutive-dismissals") return null;
  const at = typeof raw.at === "number" && Number.isFinite(raw.at) ? Math.round(raw.at) : 0;
  const count = typeof raw.count === "number" && Number.isFinite(raw.count) && raw.count > 0 ? Math.round(raw.count) : 3;
  return { reason: "consecutive-dismissals", at, count };
}

export function normalizePluginSurfacePrefs(raw: unknown): PluginSurfacePrefsState {
  if (!isRecord(raw)) return { allowReveal: true, plugins: {}, demotions: {}, restoredAt: {}, seen: [] };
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
      if (typeof value.hold === "boolean") entry.hold = value.hold;
      if (typeof value.elevated === "boolean") entry.elevated = value.elevated;
      if (typeof value.forceReveal === "boolean") entry.forceReveal = value.forceReveal;
      if (typeof value.urgentPage === "boolean") entry.urgentPage = value.urgentPage;
      if (typeof value.status === "boolean") entry.status = value.status;
      if (Object.keys(entry).length > 0) plugins[id] = entry;
    }
  }
  const demotions: Record<string, PluginSurfaceDemotion> = {};
  if (isRecord(raw.demotions)) {
    for (const [key, value] of Object.entries(raw.demotions)) {
      const id = key.trim();
      const demotion = id ? normalizeDemotion(value) : null;
      if (id && demotion) demotions[id] = demotion;
    }
  }
  const restoredAt: Record<string, number> = {};
  if (isRecord(raw.restoredAt)) {
    for (const [key, value] of Object.entries(raw.restoredAt)) {
      const id = key.trim();
      if (id && typeof value === "number" && Number.isFinite(value) && value > 0) restoredAt[id] = Math.round(value);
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
  return { allowReveal, plugins, demotions, restoredAt, seen: seen.slice(-SURFACE_SEEN_LIMIT) };
}

export function resolvedPluginSurfacePref(state: PluginSurfacePrefsState, pluginId: string): PluginSurfacePref {
  const override = state.plugins[pluginId];
  return {
    surface: override?.surface ?? DEFAULT_PLUGIN_SURFACE_PREF.surface,
    glow: override?.glow ?? DEFAULT_PLUGIN_SURFACE_PREF.glow,
    reveal: state.allowReveal && (override?.reveal ?? DEFAULT_PLUGIN_SURFACE_PREF.reveal),
    hold: override?.hold ?? DEFAULT_PLUGIN_SURFACE_PREF.hold,
    elevated: override?.elevated ?? DEFAULT_PLUGIN_SURFACE_PREF.elevated,
    forceReveal: state.allowReveal && (override?.forceReveal ?? DEFAULT_PLUGIN_SURFACE_PREF.forceReveal),
    urgentPage: override?.urgentPage ?? DEFAULT_PLUGIN_SURFACE_PREF.urgentPage,
    status: override?.status ?? DEFAULT_PLUGIN_SURFACE_PREF.status,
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
    hold: patch.hold ?? current.hold ?? DEFAULT_PLUGIN_SURFACE_PREF.hold,
    elevated: patch.elevated ?? current.elevated ?? DEFAULT_PLUGIN_SURFACE_PREF.elevated,
    forceReveal: patch.forceReveal ?? current.forceReveal ?? DEFAULT_PLUGIN_SURFACE_PREF.forceReveal,
    urgentPage: patch.urgentPage ?? current.urgentPage ?? DEFAULT_PLUGIN_SURFACE_PREF.urgentPage,
    status: patch.status ?? current.status ?? DEFAULT_PLUGIN_SURFACE_PREF.status,
  };
  const compact: Partial<PluginSurfacePref> = {};
  if (merged.surface !== DEFAULT_PLUGIN_SURFACE_PREF.surface) compact.surface = merged.surface;
  if (merged.glow !== DEFAULT_PLUGIN_SURFACE_PREF.glow) compact.glow = merged.glow;
  if (merged.reveal !== DEFAULT_PLUGIN_SURFACE_PREF.reveal) compact.reveal = merged.reveal;
  if (merged.hold !== DEFAULT_PLUGIN_SURFACE_PREF.hold) compact.hold = merged.hold;
  if (merged.elevated !== DEFAULT_PLUGIN_SURFACE_PREF.elevated) compact.elevated = merged.elevated;
  if (merged.forceReveal !== DEFAULT_PLUGIN_SURFACE_PREF.forceReveal) compact.forceReveal = merged.forceReveal;
  if (merged.urgentPage !== DEFAULT_PLUGIN_SURFACE_PREF.urgentPage) compact.urgentPage = merged.urgentPage;
  if (merged.status !== DEFAULT_PLUGIN_SURFACE_PREF.status) compact.status = merged.status;
  const nextPlugins: Record<string, Partial<PluginSurfacePref>> = { ...state.plugins };
  if (Object.keys(compact).length === 0) delete nextPlugins[id];
  else nextPlugins[id] = compact;
  return { ...state, plugins: nextPlugins };
}

export function withPluginSurfaceDemotion(
  state: PluginSurfacePrefsState,
  pluginId: string,
  demotion: PluginSurfaceDemotion | null,
): PluginSurfacePrefsState {
  const id = pluginId.trim();
  if (!id) return state;
  const current = state.demotions[id] ?? null;
  if (demotion) {
    if (
      current?.reason === demotion.reason &&
      current?.at === demotion.at &&
      current?.count === demotion.count
    ) {
      return state;
    }
    const nextDemotions: Record<string, PluginSurfaceDemotion> = { ...state.demotions, [id]: { ...demotion } };
    const nextRestoredAt: Record<string, number> = { ...state.restoredAt };
    if (demotion.at > (nextRestoredAt[id] ?? 0)) delete nextRestoredAt[id];
    return { ...state, demotions: nextDemotions, restoredAt: nextRestoredAt };
  }
  const prevRestored = state.restoredAt[id] ?? 0;
  const marker = Math.max(prevRestored, current?.at ?? 0, 1);
  if (!current && prevRestored === marker) return state;
  const nextDemotions: Record<string, PluginSurfaceDemotion> = { ...state.demotions };
  delete nextDemotions[id];
  const nextRestoredAt: Record<string, number> = { ...state.restoredAt, [id]: marker };
  return { ...state, demotions: nextDemotions, restoredAt: nextRestoredAt };
}

export function withSyncedSurfaceDemotions(
  state: PluginSurfacePrefsState,
  incoming: Readonly<Record<string, PluginSurfaceDemotion>> | undefined | null,
  options: { authoritative?: boolean } = {},
): PluginSurfacePrefsState | null {
  if (!incoming || !isRecord(incoming)) return null;
  const authoritative = options.authoritative === true;
  let changed = false;
  const nextDemotions: Record<string, PluginSurfaceDemotion> = authoritative ? {} : { ...state.demotions };
  const nextRestoredAt: Record<string, number> = { ...state.restoredAt };
  for (const [rawId, rawVal] of Object.entries(incoming)) {
    const id = rawId.trim();
    const demotion = id ? normalizeDemotion(rawVal) : null;
    if (!id || !demotion) continue;
    const restoredMark = nextRestoredAt[id] ?? 0;
    if (demotion.at <= restoredMark) continue;
    if (restoredMark > 0) {
      delete nextRestoredAt[id];
      changed = true;
    }
    const prev = state.demotions[id];
    nextDemotions[id] = demotion;
    if (!prev || prev.at !== demotion.at || prev.count !== demotion.count || prev.reason !== demotion.reason) {
      changed = true;
    }
  }
  if (authoritative) {
    for (const id of Object.keys(state.demotions)) {
      if (!(id in nextDemotions)) changed = true;
    }
  }
  return changed ? { ...state, demotions: nextDemotions, restoredAt: nextRestoredAt } : null;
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

export function surfacePolicyOf(
  state: PluginSurfacePrefsState,
  dnd = false,
): {
  allowReveal: boolean;
  defaultReveal: boolean;
  dnd: boolean;
  plugins: Record<string, Partial<PluginSurfacePref>>;
  demotions: Record<string, PluginSurfaceDemotion>;
} {
  return {
    allowReveal: state.allowReveal,
    defaultReveal: DEFAULT_PLUGIN_SURFACE_PREF.reveal,
    dnd: Boolean(dnd),
    plugins: { ...state.plugins },
    demotions: { ...state.demotions },
  };
}
