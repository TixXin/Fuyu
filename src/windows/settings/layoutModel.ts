import { DEFAULT_SETTINGS_LAYOUT, isBuiltinSettingsLayout, isValidSettingsLayoutId } from "./island-first/storage.ts";

export const EXTERNAL_LAYOUT_WAIT_MS = 300;

export interface LayoutEntryIdentity {
  readonly id: string;
  readonly owner: string;
  readonly external: boolean;
  readonly defaultSize?: { readonly width?: unknown; readonly height?: unknown };
  readonly initialCategory?: unknown;
}

export type LayoutFallbackReason = "safe-mode" | "missing" | "crashed" | null;

export interface ResolvedLayout<T extends LayoutEntryIdentity> {
  readonly activeEntry: T | null;
  readonly activeId: string;
  readonly fallbackReason: LayoutFallbackReason;
  readonly fallbackPluginId: string | null;
}

export function layoutIdOf(entry: Pick<LayoutEntryIdentity, "id" | "owner" | "external">): string {
  if (!entry.external) return entry.id;
  const candidate = entry.id.includes(":") ? entry.id : `${entry.owner}:${entry.id}`;
  return isValidSettingsLayoutId(candidate) ? candidate : `${entry.owner.toLowerCase().replace(/[^a-z0-9._/@-]/g, "-")}:${entry.id.toLowerCase().replace(/[^a-z0-9._-]/g, "-")}`.slice(0, 64);
}

export function layoutDefaultSize(entry: Pick<LayoutEntryIdentity, "defaultSize"> | null | undefined): { width: number; height: number } | undefined {
  const width = Number(entry?.defaultSize?.width);
  const height = Number(entry?.defaultSize?.height);
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return undefined;
  return { width: Math.round(width), height: Math.round(height) };
}

export function findLayoutEntry<T extends LayoutEntryIdentity>(layoutId: string, entries: readonly T[]): T | null {
  return entries.find((entry) => layoutIdOf(entry) === layoutId) ?? null;
}

export function resolveActiveLayout<T extends LayoutEntryIdentity>(
  preferredId: string,
  entries: readonly T[],
  options: { safeMode?: boolean; failedIds?: ReadonlySet<string> } = {},
): ResolvedLayout<T> {
  const safeMode = Boolean(options.safeMode);
  const failedIds = options.failedIds;
  const classicEntry = findLayoutEntry(DEFAULT_SETTINGS_LAYOUT, entries);
  const target = findLayoutEntry(preferredId, entries);

  if (safeMode && !isBuiltinSettingsLayout(preferredId)) {
    return { activeEntry: classicEntry, activeId: DEFAULT_SETTINGS_LAYOUT, fallbackReason: "safe-mode", fallbackPluginId: target?.owner ?? null };
  }
  if (failedIds?.has(preferredId) && preferredId !== DEFAULT_SETTINGS_LAYOUT) {
    return { activeEntry: classicEntry, activeId: DEFAULT_SETTINGS_LAYOUT, fallbackReason: "crashed", fallbackPluginId: target?.owner ?? null };
  }
  if (target) {
    return { activeEntry: target, activeId: layoutIdOf(target), fallbackReason: null, fallbackPluginId: null };
  }
  return { activeEntry: classicEntry, activeId: DEFAULT_SETTINGS_LAYOUT, fallbackReason: preferredId === DEFAULT_SETTINGS_LAYOUT ? null : "missing", fallbackPluginId: null };
}

export function shouldWaitForExternalLayout<T extends LayoutEntryIdentity>(
  preferredId: string,
  entries: readonly T[],
  options: { safeMode?: boolean; timedOut?: boolean; failedIds?: ReadonlySet<string> } = {},
): boolean {
  if (options.safeMode || options.timedOut) return false;
  if (isBuiltinSettingsLayout(preferredId)) return false;
  if (options.failedIds?.has(preferredId)) return false;
  return findLayoutEntry(preferredId, entries) === null;
}

export function isEscapeLayoutShortcut(event: {
  readonly key: string;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
  readonly altKey: boolean;
}): boolean {
  return (event.metaKey || event.ctrlKey) && event.shiftKey && !event.altKey && event.key.toLowerCase() === "l";
}
