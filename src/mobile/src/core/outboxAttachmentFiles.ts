import { Directory, File, FileMode } from "expo-file-system";
import { Platform } from "react-native";
import type { Source } from "./fileTransfer.ts";
import { transferError } from "./fileTransfer.ts";
import type { OutboxEntry } from "./outbox.ts";
import { pruneOrphanStageFiles } from "./outboxAttachmentPrune.ts";
import { OUTBOX_FILES_DIR } from "./outboxMigration.ts";
import { legacyCacheOutboxDir, outboxRootDir } from "./outboxStore.ts";
import { fileSource } from "./phoneFiles.ts";
import type { DraftAttachment, OutboxAttachment } from "./sessionAttachments.ts";

const COPY_CHUNK = 512 * 1024;
const SAFE_EXT = /^\.[a-z0-9]{1,10}$/i;
const stagedThisSession = new Set<string>();

function stageDir(): Directory {
  return new Directory(outboxRootDir(), OUTBOX_FILES_DIR);
}

function allowedStageRoots(): string[] {
  const roots = [stageDir().uri];
  const legacy = new Directory(legacyCacheOutboxDir(), OUTBOX_FILES_DIR).uri;
  if (legacy !== roots[0]) roots.push(legacy);
  return roots;
}

function safeExt(name: string): string {
  const leaf = name.split(/[\\/]/).pop() ?? "";
  const dot = leaf.lastIndexOf(".");
  if (dot <= 0) return "";
  const ext = leaf.slice(dot);
  return SAFE_EXT.test(ext) ? ext.toLowerCase() : "";
}

function randomToken(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(8));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

async function copyIntoStage(sourceUri: string, targetName: string): Promise<{ uri: string; bytes: number }> {
  const dir = stageDir();
  if (!dir.exists) dir.create({ intermediates: true, idempotent: true });
  const src = new File(sourceUri);
  if (!src.exists) throw transferError("LOCAL_FILE_MISSING", "attachment source file is missing");
  const dst = new File(dir, targetName);
  stagedThisSession.add(dst.uri);
  if (dst.exists) dst.delete();
  dst.create();
  const from = src.open(FileMode.ReadOnly);
  const to = dst.open(FileMode.WriteOnly);
  let total = 0;
  try {
    for (;;) {
      const chunk = await from.readBytes(COPY_CHUNK);
      if (!chunk.length) break;
      await to.writeBytes(chunk);
      total += chunk.length;
    }
  } catch (error) {
    try {
      if (dst.exists) dst.delete();
    } catch {
      undefined;
    }
    throw error;
  } finally {
    try {
      from.close();
    } catch {
      undefined;
    }
    try {
      to.close();
    } catch {
      undefined;
    }
  }
  return { uri: dst.uri, bytes: total };
}

export async function stageOutboxAttachments(
  drafts: readonly DraftAttachment[],
  demo = false,
): Promise<OutboxAttachment[]> {
  if (!drafts.length) return [];
  if (demo || Platform.OS === "web") {
    return drafts.map((item) => ({
      id: item.id,
      uri: item.uri,
      name: item.name,
      bytes: item.bytes,
      mime: item.mime,
      kind: item.kind,
    }));
  }
  const staged: OutboxAttachment[] = [];
  try {
    for (const item of drafts) {
      const fileName = `att-${randomToken()}${safeExt(item.name)}`;
      const copied = await copyIntoStage(item.uri, fileName);
      staged.push({
        id: item.id,
        uri: copied.uri,
        name: item.name,
        bytes: copied.bytes,
        mime: item.mime,
        kind: item.kind,
      });
    }
    return staged;
  } catch (error) {
    cleanupStageUris(staged.map((item) => item.uri));
    throw error;
  }
}

function cleanupStageUris(uris: readonly string[]): void {
  if (Platform.OS === "web") return;
  const roots = allowedStageRoots();
  for (const uri of uris) {
    stagedThisSession.delete(uri);
    if (!uri || !roots.some((root) => uri.startsWith(root))) continue;
    try {
      const file = new File(uri);
      if (file.exists) file.delete();
    } catch {
      continue;
    }
  }
}

export function cleanupOutboxAttachments(entries: readonly OutboxEntry[]): void {
  const uris: string[] = [];
  for (const entry of entries) {
    for (const att of entry.attachments ?? []) uris.push(att.uri);
  }
  cleanupStageUris(uris);
}

export function pruneOrphanOutboxAttachments(entries: readonly OutboxEntry[]): number {
  if (Platform.OS === "web") return 0;
  const dir = stageDir();
  if (!dir.exists) return 0;
  return pruneOrphanStageFiles({
    stageDirUri: dir.uri,
    listFiles: () => dir.list().filter((item): item is File => item instanceof File).map((item) => item.uri),
    deleteFile: (uri) => {
      const file = new File(uri);
      if (file.exists) file.delete();
    },
    entries,
    protectedUris: stagedThisSession,
  });
}

export function sourceFromOutboxAttachment(att: OutboxAttachment, demo = false): Source {
  if (demo || Platform.OS === "web") {
    const sample = new TextEncoder().encode(`demo:${att.name}`);
    return {
      name: att.name,
      bytes: sample.byteLength,
      read: async (offset, length) => sample.subarray(offset, offset + length),
    };
  }
  const file = new File(att.uri);
  if (!file.exists) throw transferError("LOCAL_FILE_MISSING", "attachment file is missing on device");
  return fileSource(file, att.name);
}
