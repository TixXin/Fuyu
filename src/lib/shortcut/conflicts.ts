export type ShortcutOwner = { id: string; label: string; shortcut: string; home?: string };

export type ShortcutConflict = { shortcut: string; owners: ShortcutOwner[] };

export type ShortcutTakenBy = (shortcut: string, selfId: string) => string | null;

const MODIFIER_ALIASES: Record<string, string> = {
  control: "ctrl",
  ctrl: "ctrl",
  alt: "alt",
  shift: "shift",
  win: "win",
  meta: "win",
  super: "win",
};

export function shortcutKey(shortcut: string) {
  const parts = shortcut.split("+").map((part) => part.trim().toLowerCase()).filter(Boolean);
  const key = parts.pop() ?? "";
  const modifiers = [...new Set(parts.map((part) => MODIFIER_ALIASES[part] ?? part))].sort();
  return [...modifiers, key].join("+");
}

export function findShortcutOwners(shortcut: string, owners: readonly ShortcutOwner[], selfId = "") {
  const wanted = shortcutKey(shortcut);
  if (!wanted) return [];
  return owners.filter((owner) => owner.id !== selfId && shortcutKey(owner.shortcut) === wanted);
}

export function findShortcutOwnerRow(shortcut: string, owners: readonly ShortcutOwner[], selfId: string) {
  return findShortcutOwners(shortcut, owners, selfId)[0];
}

export function findShortcutOwner(shortcut: string, owners: readonly ShortcutOwner[], selfId: string) {
  return findShortcutOwnerRow(shortcut, owners, selfId)?.label ?? null;
}

export function findShortcutConflicts(owners: readonly ShortcutOwner[]): ShortcutConflict[] {
  const byKey = new Map<string, ShortcutOwner[]>();
  for (const owner of owners) {
    const key = shortcutKey(owner.shortcut);
    if (!key) continue;
    const list = byKey.get(key) ?? [];
    if (!list.some((existing) => existing.id === owner.id)) list.push(owner);
    byKey.set(key, list);
  }
  return [...byKey.values()]
    .filter((group) => group.length > 1)
    .map((group) => ({ shortcut: group[0].shortcut, owners: group }));
}
