export const ACCESS_KINDS = ["services", "network", "files", "programs"] as const;

export type AccessKind = (typeof ACCESS_KINDS)[number];

export interface AccessEntry {
  name: string;
  first: number;
  last: number;
  count: number;
  detail: string[];
  fresh: boolean;
  ip?: boolean;
  undeclared?: boolean;
  folded?: boolean;
}

export interface PluginAccess {
  plugin: string;
  version: string | null;
  since: number | null;
  previousVersion: string | null;
  recording: Record<AccessKind, boolean>;
  kinds: Record<AccessKind, AccessEntry[]>;
  dropped: Partial<Record<AccessKind, number>>;
}

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

function entryOf(value: unknown): AccessEntry | null {
  if (!isObject(value) || typeof value.name !== "string") return null;
  const number = (field: unknown) => (typeof field === "number" && Number.isFinite(field) ? field : 0);
  return {
    name: value.name,
    first: number(value.first),
    last: number(value.last),
    count: number(value.count),
    detail: Array.isArray(value.detail) ? value.detail.filter((item): item is string => typeof item === "string") : [],
    fresh: value.fresh === true,
    ...(value.ip === true ? { ip: true } : {}),
    ...(value.undeclared === true ? { undeclared: true } : {}),
    ...(value.folded === true ? { folded: true } : {}),
  };
}

export function normalizeAccess(plugin: string, value: unknown): PluginAccess {
  const data = isObject(value) ? value : {};
  const kinds = isObject(data.kinds) ? data.kinds : {};
  const recording = isObject(data.recording) ? data.recording : {};
  const dropped = isObject(data.dropped) ? data.dropped : {};
  const text = (field: unknown) => (typeof field === "string" && field ? field : null);
  return {
    plugin,
    version: text(data.version),
    since: typeof data.since === "number" ? data.since : null,
    previousVersion: text(data.previousVersion),
    recording: Object.fromEntries(ACCESS_KINDS.map((kind) => [kind, recording[kind] !== false])) as Record<AccessKind, boolean>,
    kinds: Object.fromEntries(ACCESS_KINDS.map((kind) => [kind, (Array.isArray(kinds[kind]) ? kinds[kind] : []).map(entryOf).filter((entry): entry is AccessEntry => entry !== null)])) as Record<AccessKind, AccessEntry[]>,
    dropped: Object.fromEntries(ACCESS_KINDS.flatMap((kind) => (typeof dropped[kind] === "number" && dropped[kind] > 0 ? [[kind, dropped[kind]]] : []))),
  };
}
