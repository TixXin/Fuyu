export type ActionDoc = { id: string } & Record<string, unknown>;
export type MirrorItem = { id: string; doc: ActionDoc };
export type MirrorLocal = { seen: Record<string, string> };

export type MirrorPlan = {
  save: ActionDoc[];
  remove: string[];
  mirror: MirrorItem[];
  seen: Record<string, string>;
  mirrorChanged: boolean;
  seenChanged: boolean;
};

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function canonical(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (isObject(value)) return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
  return JSON.stringify(value) ?? "null";
}

export function fingerprint(doc: unknown): string {
  const text = canonical(doc);
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return `${text.length.toString(36)}-${hash.toString(36)}`;
}

export function parseMirror(raw: string | null): MirrorItem[] {
  if (raw === null) return [];
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return [];
  }
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const items: MirrorItem[] = [];
  for (const item of value) {
    if (!isObject(item) || typeof item.id !== "string" || !isObject(item.doc) || item.doc.id !== item.id || seen.has(item.id)) continue;
    seen.add(item.id);
    items.push({ id: item.id, doc: item.doc as ActionDoc });
  }
  return items;
}

export function normalizeMirrorLocal(value: unknown): MirrorLocal {
  const seen: Record<string, string> = {};
  if (isObject(value) && isObject(value.seen)) {
    for (const [id, print] of Object.entries(value.seen)) if (typeof print === "string") seen[id] = print;
  }
  return { seen };
}

export function reconcileMirror(host: readonly ActionDoc[], mirror: readonly MirrorItem[], local: MirrorLocal, unknown: ReadonlySet<string> = new Set()): MirrorPlan {
  const damaged = new Set([...unknown].map((id) => id.toLowerCase()));
  const hostById = new Map(host.map((doc) => [doc.id, doc]));
  const mirrorById = new Map(mirror.map((item) => [item.id, item.doc]));
  const ids = [...new Set([...hostById.keys(), ...mirrorById.keys(), ...Object.keys(local.seen)])];
  const save: ActionDoc[] = [];
  const remove: string[] = [];
  const final = new Map<string, ActionDoc>();
  const seen: Record<string, string> = {};
  for (const id of ids) {
    const fromHost = hostById.get(id) ?? null;
    const fromMirror = mirrorById.get(id) ?? null;
    const h = fromHost ? fingerprint(fromHost) : null;
    const m = fromMirror ? fingerprint(fromMirror) : null;
    const s = local.seen[id] ?? null;
    if (damaged.has(id.toLowerCase()) && !fromHost) {
      if (fromMirror) final.set(id, fromMirror);
      if (s !== null) seen[id] = s;
      continue;
    }
    let kept: ActionDoc | null = fromHost;
    if (h !== m && m !== s && h === s) {
      kept = fromMirror;
      if (fromMirror) save.push(fromMirror);
      else remove.push(id);
    }
    if (kept) {
      final.set(id, kept);
      seen[id] = fingerprint(kept);
    }
  }
  const order = [...host.map((doc) => doc.id), ...mirror.map((item) => item.id)].filter((id, index, all) => final.has(id) && all.indexOf(id) === index);
  const next = order.map((id) => ({ id, doc: final.get(id) as ActionDoc }));
  const mirrorChanged = canonical(next) !== canonical(mirror.map((item) => ({ id: item.id, doc: item.doc })));
  const seenChanged = canonical(seen) !== canonical(local.seen);
  return { save, remove, mirror: next, seen, mirrorChanged, seenChanged };
}
