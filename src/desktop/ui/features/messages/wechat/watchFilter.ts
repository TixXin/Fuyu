const SEPARATOR = /[\r\n,，、]+/;

export function parseWatchContacts(raw: string): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const part of raw.split(SEPARATOR)) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const key = trimmed.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(trimmed);
  }
  return out;
}

export function formatWatchContacts(contacts: readonly string[]): string {
  return contacts.join("\n");
}

export function normalizeWatchContacts(value: unknown): string[] {
  if (typeof value === "string") return parseWatchContacts(value);
  if (!Array.isArray(value)) return [];
  const out: string[] = [];
  const seen = new Set<string>();
  for (const entry of value) {
    if (typeof entry !== "string") continue;
    for (const contact of parseWatchContacts(entry)) {
      const key = contact.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(contact);
    }
  }
  return out;
}
