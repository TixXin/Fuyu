import type { OutboxEntry } from "./outbox.ts";

function normalizeRoot(uri: string): string {
  if (!uri) return "";
  return uri.endsWith("/") ? uri : `${uri}/`;
}

function isDirectChildInsideRoot(root: string, candidate: string): boolean {
  if (!root || !candidate || !candidate.startsWith(root)) return false;
  const rel = candidate.slice(root.length);
  if (!rel || rel.includes("/") || rel.includes("\\") || rel === "." || rel === ".." || rel.includes("..")) {
    return false;
  }
  return true;
}

export function selectOrphanOutboxFileUris(
  stageDirUri: string,
  existingFileUris: readonly string[],
  entries: readonly OutboxEntry[],
  protectedUris?: ReadonlySet<string>,
): string[] {
  const root = normalizeRoot(stageDirUri);
  if (!root) return [];
  const kept = new Set<string>();
  for (const entry of entries) {
    for (const att of entry.attachments ?? []) {
      if (att.uri) kept.add(att.uri);
    }
  }
  if (protectedUris) {
    for (const uri of protectedUris) {
      if (uri) kept.add(uri);
    }
  }
  const orphans: string[] = [];
  for (const uri of existingFileUris) {
    if (!isDirectChildInsideRoot(root, uri)) continue;
    if (kept.has(uri)) continue;
    orphans.push(uri);
  }
  return orphans;
}

export function pruneOrphanStageFiles(input: {
  stageDirUri: string;
  listFiles: () => readonly string[];
  deleteFile: (uri: string) => void;
  entries: readonly OutboxEntry[];
  protectedUris?: ReadonlySet<string>;
}): number {
  let existing: readonly string[];
  try {
    existing = input.listFiles();
  } catch {
    return 0;
  }
  const orphans = selectOrphanOutboxFileUris(input.stageDirUri, existing, input.entries, input.protectedUris);
  let removed = 0;
  for (const uri of orphans) {
    try {
      input.deleteFile(uri);
      removed += 1;
    } catch {
      continue;
    }
  }
  return removed;
}
