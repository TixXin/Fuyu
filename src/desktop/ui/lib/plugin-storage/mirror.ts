export const STORAGE_MIRROR_KEY = "fuyu-plugin-storage";
export const STORAGE_MIRROR_LOCAL_KEY = "fuyu-plugin-storage-local";
export const MAX_PLUGIN_STORAGE_BYTES = 32 * 1024;

export type StorageValues = Record<string, unknown>;
export type StorageItem = { id: string; values: StorageValues };
export type StorageLocal = { seen: Record<string, string> };

export type StoragePlan = {
  replace: StorageItem[];
  mirror: StorageItem[];
  seen: Record<string, string>;
  mirrorChanged: boolean;
  seenChanged: boolean;
};

const SEGMENT = /^[A-Za-z0-9@_][A-Za-z0-9@._-]{0,127}$/;

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isStorageId(id: unknown): id is string {
  if (typeof id !== "string") return false;
  const parts = id.split("/");
  const scoped = parts.length === 2 && parts[0].startsWith("@");
  return (parts.length === 1 || scoped) && parts.every((part) => SEGMENT.test(part) && !part.endsWith("."));
}

function canonical(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (isObject(value)) return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
  return JSON.stringify(value) ?? "null";
}

export function storagePrint(values: StorageValues): string {
  const text = canonical(values);
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return `${text.length.toString(36)}-${hash.toString(36)}`;
}

function fits(values: StorageValues) {
  return new TextEncoder().encode(JSON.stringify(values)).length <= MAX_PLUGIN_STORAGE_BYTES;
}

export function normalizeStorageMirror(value: unknown): StorageItem[] {
  if (!Array.isArray(value)) return [];
  const taken = new Set<string>();
  const items: StorageItem[] = [];
  for (const raw of value as unknown[]) {
    if (!isObject(raw) || !isStorageId(raw.id) || taken.has(raw.id) || !isObject(raw.values) || Object.keys(raw.values).length === 0 || !fits(raw.values)) continue;
    taken.add(raw.id);
    items.push({ id: raw.id, values: raw.values });
  }
  return items;
}

export function parseStorageMirror(text: string | null | undefined): StorageItem[] {
  if (typeof text !== "string") return [];
  try {
    return normalizeStorageMirror(JSON.parse(text));
  } catch {
    return [];
  }
}

export function normalizeStorageLocal(value: unknown): StorageLocal {
  const seen: Record<string, string> = {};
  if (isObject(value) && isObject(value.seen)) {
    for (const [id, print] of Object.entries(value.seen)) if (isStorageId(id) && typeof print === "string") seen[id] = print;
  }
  return { seen };
}

export function reconcileStorage(host: readonly StorageItem[], mirror: readonly StorageItem[], local: StorageLocal): StoragePlan {
  const hostById = new Map(host.filter((item) => Object.keys(item.values).length > 0).map((item) => [item.id, item.values]));
  const mirrorById = new Map(mirror.map((item) => [item.id, item.values]));
  const ids = [...new Set([...hostById.keys(), ...mirrorById.keys(), ...Object.keys(local.seen)])];
  const replace: StorageItem[] = [];
  const kept = new Map<string, StorageValues>();
  const seen: Record<string, string> = {};
  for (const id of ids) {
    const fromHost = hostById.get(id);
    const fromMirror = mirrorById.get(id);
    const h = fromHost ? storagePrint(fromHost) : null;
    const m = fromMirror ? storagePrint(fromMirror) : null;
    const s = local.seen[id] ?? null;
    if (fromMirror && m !== h && m !== s && (h === null || h === s)) {
      replace.push({ id, values: fromMirror });
      kept.set(id, fromMirror);
      seen[id] = m as string;
      continue;
    }
    if (!fromHost) continue;
    seen[id] = h as string;
    if (fromMirror || h !== s) kept.set(id, fromHost);
  }
  const order = [...mirror.map((item) => item.id), ...host.map((item) => item.id)].filter((id, index, all) => kept.has(id) && all.indexOf(id) === index);
  const next = order.map((id) => ({ id, values: kept.get(id) as StorageValues }));
  const mirrorChanged = canonical(next) !== canonical(mirror);
  const seenChanged = canonical(seen) !== canonical(local.seen);
  return { replace, mirror: next, seen, mirrorChanged, seenChanged };
}
