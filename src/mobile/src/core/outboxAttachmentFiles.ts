import { Directory, File, FileMode, type FileHandle } from "expo-file-system";
import { Platform } from "react-native";
import type { Source } from "./fileTransfer.ts";
import { transferError } from "./fileTransfer.ts";
import type { OutboxEntry } from "./outbox.ts";
import {
  createDecryptedAttachmentSource,
  encryptAttachmentStream,
  type RawByteReader,
  type RawByteWriter,
} from "./outboxAttachmentCrypto.ts";
import { pruneOrphanStageFiles } from "./outboxAttachmentPrune.ts";
import { OUTBOX_FILES_DIR } from "./outboxMigration.ts";
import {
  ensureOutboxKey,
  legacyCacheOutboxDir,
  outboxRootDir,
  readOutboxKey,
  setOutboxKeyGuard,
} from "./outboxStore.ts";
import type { DraftAttachment, OutboxAttachment } from "./sessionAttachments.ts";

const stagedThisSession = new Set<string>();

setOutboxKeyGuard(() => stagedThisSession.size === 0);

function stageDir(): Directory {
  return new Directory(outboxRootDir(), OUTBOX_FILES_DIR);
}

function allowedStageRoots(): string[] {
  const roots = [stageDir().uri];
  const legacy = new Directory(legacyCacheOutboxDir(), OUTBOX_FILES_DIR).uri;
  if (legacy !== roots[0]) roots.push(legacy);
  return roots;
}

function randomToken(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(8));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

function fileByteReader(file: File): RawByteReader {
  let handle: FileHandle | null = null;
  return {
    bytes: file.size ?? 0,
    async read(offset, length) {
      handle ??= file.open(FileMode.ReadOnly);
      handle.offset = offset;
      return handle.readBytes(length);
    },
    close() {
      try {
        handle?.close();
      } catch {
        return;
      }
      handle = null;
    },
  };
}

function fileByteWriter(file: File): RawByteWriter {
  const handle = file.open(FileMode.WriteOnly);
  let open = true;
  return {
    async write(bytes) {
      await handle.writeBytes(bytes);
    },
    close() {
      if (!open) return;
      open = false;
      try {
        handle.close();
      } catch {
        return;
      }
    },
  };
}

async function encryptIntoStage(
  attachmentId: string,
  sourceUri: string,
  targetName: string,
  keyBase64Url: string,
): Promise<{ uri: string; bytes: number }> {
  const dir = stageDir();
  if (!dir.exists) dir.create({ intermediates: true, idempotent: true });
  const src = new File(sourceUri);
  if (!src.exists) throw transferError("LOCAL_FILE_MISSING", "attachment source file is missing");
  const dst = new File(dir, targetName);
  const tmp = new File(dir, `.tmp-${targetName}`);
  stagedThisSession.add(dst.uri);
  if (tmp.exists) tmp.delete();
  tmp.create({ intermediates: true, overwrite: true });
  const reader = fileByteReader(src);
  const writer = fileByteWriter(tmp);
  let plainBytes = 0;
  try {
    const res = await encryptAttachmentStream({
      attachmentId,
      keyBase64Url,
      source: reader,
      sink: writer,
    });
    plainBytes = res.plainBytes;
    writer.close?.();
    await tmp.move(dst, { overwrite: true });
  } catch (error) {
    stagedThisSession.delete(dst.uri);
    writer.close?.();
    try {
      if (tmp.exists) tmp.delete();
    } catch {
      undefined;
    }
    try {
      if (dst.exists) dst.delete();
    } catch {
      undefined;
    }
    throw error;
  } finally {
    reader.close?.();
  }
  return { uri: dst.uri, bytes: plainBytes };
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
  const key = await ensureOutboxKey();
  if (!key) throw transferError("FAILED", "outbox encryption key is unavailable");
  const staged: OutboxAttachment[] = [];
  try {
    for (const item of drafts) {
      const fileName = `att-${randomToken()}.enc`;
      const copied = await encryptIntoStage(item.id, item.uri, fileName, key);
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

export async function sourceFromOutboxAttachment(att: OutboxAttachment, demo = false): Promise<Source> {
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
  const key = await readOutboxKey();
  return createDecryptedAttachmentSource({
    attachmentId: att.id,
    name: att.name,
    keyBase64Url: key,
    raw: fileByteReader(file),
    allowLegacyPlaintext: true,
  });
}
