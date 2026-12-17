import { closeSync, existsSync, mkdirSync, openSync, renameSync, rmSync, writeSync } from "node:fs";
import { join, resolve } from "node:path";
import { fromBase64Url, randomBytes, toBase64Url } from "../../../../../packages/mobile-client/src/index.mjs";
import { integer, ParamError, text } from "./model.ts";
import { assertInsideRoot, cleanOrphanParts, listDiskFiles, PART_PREFIX, quietly, removeEmptyDirs, type DiskEntry } from "./sessionAttachmentDisk.ts";
import {
  ATTACHMENT_ACTIVE_GRACE_MS,
  ATTACHMENT_DIRECT_BYTES,
  ATTACHMENT_MAX_PER_PROMPT,
  ATTACHMENT_MAX_SESSION_FILES,
  ATTACHMENT_MAX_TOTAL_FILES,
  ATTACHMENT_RELAY_BYTES,
  ATTACHMENT_SESSION_BYTES,
  ATTACHMENT_SWEEP_MS,
  ATTACHMENT_TOTAL_BYTES,
  ATTACHMENT_TTL_MS,
  attachmentError,
  attachmentLimit,
  attachmentLink,
  composePromptWithAttachments,
  formatAttachmentStamp,
  kindFromParams,
  safeDisplayName,
  safeExtension,
  sessionDirHash,
  validateAttachmentSessionRef,
  type AttachmentCaller,
  type AttachmentKind,
} from "./sessionAttachmentRules.ts";
import { CHUNK_BYTES, IDLE_MS, MAX_PER_DEVICE, paceFor } from "./shelfTransfer.ts";

export {
  ATTACHMENT_ACTIVE_GRACE_MS,
  ATTACHMENT_DIRECT_BYTES,
  ATTACHMENT_MAX_PER_PROMPT,
  ATTACHMENT_MAX_SESSION_FILES,
  ATTACHMENT_MAX_TOTAL_FILES,
  ATTACHMENT_RELAY_BYTES,
  ATTACHMENT_SESSION_BYTES,
  ATTACHMENT_SWEEP_MS,
  ATTACHMENT_TOTAL_BYTES,
  ATTACHMENT_TTL_MS,
  attachmentLimit,
  composePromptWithAttachments,
  safeDisplayName,
  safeExtension,
  validateAttachmentSessionRef,
  type AttachmentCaller,
  type AttachmentKind,
};

const CHUNK_TEXT = Math.ceil((CHUNK_BYTES * 4) / 3) + 4;

type Params = Record<string, unknown>;
type Ref = { provider: string; sessionId: string };

interface PendingUpload {
  id: string;
  deviceId: string;
  provider: string;
  sessionId: string;
  sessionDir: string;
  displayName: string;
  ext: string;
  mime: string;
  kind: AttachmentKind;
  bytes: number;
  received: number;
  next: number;
  fd: number;
  part: string;
  touched: number;
}

export interface StoredAttachment {
  id: string;
  deviceId: string;
  provider: string;
  sessionId: string;
  path: string;
  name: string;
  mime: string;
  kind: AttachmentKind;
  bytes: number;
  createdAt: number;
}

export interface AttachmentStoreOptions {
  now?: () => number;
  maxSessionBytes?: number;
  maxTotalBytes?: number;
  maxSessionFiles?: number;
  maxTotalFiles?: number;
  maxPendingPerDevice?: number;
  ttlMs?: number;
  activeGraceMs?: number;
}

function randomHex(byteCount: number): string {
  return Array.from(randomBytes(byteCount), (b) => b.toString(16).padStart(2, "0")).join("");
}

export class SessionAttachmentStore {
  readonly rootDir: string;
  readonly uploads = new Map<string, PendingUpload>();
  readonly ready = new Map<string, StoredAttachment>();
  private readonly inflightStarts = new Map<string, number>();
  private readonly now: () => number;
  private readonly maxSessionBytes: number;
  private readonly maxTotalBytes: number;
  private readonly maxSessionFiles: number;
  private readonly maxTotalFiles: number;
  private readonly maxPendingPerDevice: number;
  private readonly ttlMs: number;
  private readonly activeGraceMs: number;

  constructor(rootDir: string, options: AttachmentStoreOptions = {}) {
    this.rootDir = resolve(rootDir);
    this.now = options.now ?? Date.now;
    this.maxSessionBytes = options.maxSessionBytes ?? ATTACHMENT_SESSION_BYTES;
    this.maxTotalBytes = options.maxTotalBytes ?? ATTACHMENT_TOTAL_BYTES;
    this.maxSessionFiles = options.maxSessionFiles ?? ATTACHMENT_MAX_SESSION_FILES;
    this.maxTotalFiles = options.maxTotalFiles ?? ATTACHMENT_MAX_TOTAL_FILES;
    this.maxPendingPerDevice = options.maxPendingPerDevice ?? MAX_PER_DEVICE;
    this.ttlMs = options.ttlMs ?? ATTACHMENT_TTL_MS;
    this.activeGraceMs = options.activeGraceMs ?? ATTACHMENT_ACTIVE_GRACE_MS;
    cleanOrphanParts(this.rootDir);
    this.sweepExpiredFiles();
  }

  private removeStoredByPath(targetPath: string): void {
    const resolved = resolve(targetPath);
    for (const [id, entry] of [...this.ready.entries()]) {
      if (resolve(entry.path) === resolved) this.ready.delete(id);
    }
  }

  private sweepExpiredFiles(): void {
    const cutoff = this.now() - this.ttlMs;
    for (const entry of listDiskFiles(this.rootDir)) {
      if (entry.mtimeMs < cutoff) {
        quietly(() => rmSync(entry.path, { force: true }));
        this.removeStoredByPath(entry.path);
      }
    }
    for (const [id, item] of [...this.ready.entries()]) {
      if (item.createdAt < cutoff || !existsSync(item.path)) this.ready.delete(id);
    }
    removeEmptyDirs(this.rootDir);
  }

  private pendingStatsFor(sessionDir?: string): { bytes: number; count: number } {
    let bytes = 0;
    let count = 0;
    for (const item of this.uploads.values()) {
      if (!sessionDir || item.sessionDir === sessionDir) {
        bytes += item.bytes;
        count += 1;
      }
    }
    return { bytes, count };
  }

  private ensureQuota(sessionDir: string, incomingBytes: number): void {
    this.sweepExpiredFiles();
    const graceCutoff = this.now() - this.activeGraceMs;
    let files = listDiskFiles(this.rootDir);

    const sessionFits = () => {
      const pending = this.pendingStatsFor(sessionDir);
      const disk = files.filter((f) => f.dir === sessionDir);
      const bytes = disk.reduce((acc, f) => acc + f.size, 0) + pending.bytes + incomingBytes;
      const count = disk.length + pending.count + 1;
      return bytes <= this.maxSessionBytes && count <= this.maxSessionFiles;
    };
    const totalFits = () => {
      const pending = this.pendingStatsFor();
      const bytes = files.reduce((acc, f) => acc + f.size, 0) + pending.bytes + incomingBytes;
      const count = files.length + pending.count + 1;
      return bytes <= this.maxTotalBytes && count <= this.maxTotalFiles;
    };

    const evictOldest = (filter: (f: DiskEntry) => boolean, fits: () => boolean) => {
      const candidates = files.filter((f) => filter(f) && f.mtimeMs < graceCutoff).sort((a, b) => a.mtimeMs - b.mtimeMs);
      for (const victim of candidates) {
        if (fits()) break;
        quietly(() => rmSync(victim.path, { force: true }));
        this.removeStoredByPath(victim.path);
        files = files.filter((f) => f.path !== victim.path);
      }
    };

    if (!sessionFits()) {
      evictOldest((f) => f.dir === sessionDir, sessionFits);
      if (!sessionFits()) throw attachmentError("QUOTA_EXCEEDED", "session attachment storage quota exceeded");
    }

    if (!totalFits()) {
      evictOldest(() => true, totalFits);
      if (!totalFits()) throw attachmentError("QUOTA_EXCEEDED", "total attachment storage quota exceeded");
    }
  }

  private activeCount(deviceId: string): number {
    this.sweepUploads();
    let count = this.inflightStarts.get(deviceId) ?? 0;
    for (const item of this.uploads.values()) if (item.deviceId === deviceId) count += 1;
    return count;
  }

  private dropUpload(item: PendingUpload): void {
    this.uploads.delete(item.id);
    quietly(() => closeSync(item.fd));
    quietly(() => rmSync(item.part, { force: true }));
  }

  private findUpload(params: Params, caller: AttachmentCaller): PendingUpload {
    const id = text(params, "upload", 64) as string;
    const found = this.uploads.get(id);
    if (!found || found.deviceId !== caller.deviceId) {
      throw attachmentError("NOT_FOUND", "that attachment upload is over or belongs to another phone");
    }
    const limit = attachmentLimit(attachmentLink(caller));
    if (found.bytes > limit) {
      this.dropUpload(found);
      throw attachmentError("TOO_LARGE", `attachments over ${limit} bytes cannot go over this connection`);
    }
    found.touched = this.now();
    return found;
  }

  async start(params: Params, caller: AttachmentCaller) {
    const ref = validateAttachmentSessionRef(params);
    const rawName = text(params, "name", 512) as string;
    const bytes = integer(params, "bytes", 0, Number.MAX_SAFE_INTEGER) as number;
    const mime = text(params, "mime", 128, true) ?? "application/octet-stream";
    const kindRaw = text(params, "kind", 16, true);
    if (kindRaw !== undefined && kindRaw !== "image" && kindRaw !== "file") {
      throw new ParamError("kind must be image or file");
    }
    const limit = attachmentLimit(attachmentLink(caller));
    if (bytes > limit) {
      throw attachmentError("TOO_LARGE", `attachments over ${limit} bytes cannot go over this connection`);
    }
    if (this.activeCount(caller.deviceId) >= this.maxPendingPerDevice) {
      throw attachmentError("BUSY", `at most ${this.maxPendingPerDevice} uploads per phone at once`);
    }
    this.inflightStarts.set(caller.deviceId, (this.inflightStarts.get(caller.deviceId) ?? 0) + 1);
    try {
      const subDir = await sessionDirHash(ref.provider, ref.sessionId);
      const sessionDir = assertInsideRoot(this.rootDir, join(this.rootDir, subDir));
      this.ensureQuota(sessionDir, bytes);

      const id = toBase64Url(randomBytes(12));
      const part = assertInsideRoot(this.rootDir, join(sessionDir, `${PART_PREFIX}${id}`));
      let fd: number;
      try {
        mkdirSync(sessionDir, { recursive: true });
        fd = openSync(part, "w");
      } catch (error) {
        throw attachmentError("FAILED", (error as Error)?.message ?? "could not create temporary attachment file");
      }
      const displayName = safeDisplayName(rawName);
      const ext = safeExtension(rawName, mime);
      const kind = kindFromParams(kindRaw, mime);
      this.uploads.set(id, {
        id,
        deviceId: caller.deviceId,
        provider: ref.provider,
        sessionId: ref.sessionId,
        sessionDir,
        displayName,
        ext,
        mime,
        kind,
        bytes,
        received: 0,
        next: 0,
        fd,
        part,
        touched: this.now(),
      });
      return {
        upload: id,
        chunkBytes: CHUNK_BYTES,
        chunks: Math.ceil(bytes / CHUNK_BYTES),
        paceMs: paceFor(attachmentLink(caller)),
        maxBytes: limit,
      };
    } finally {
      const left = (this.inflightStarts.get(caller.deviceId) ?? 1) - 1;
      if (left > 0) this.inflightStarts.set(caller.deviceId, left);
      else this.inflightStarts.delete(caller.deviceId);
    }
  }

  chunk(params: Params, caller: AttachmentCaller) {
    const item = this.findUpload(params, caller);
    const index = integer(params, "index", 0, Number.MAX_SAFE_INTEGER) as number;
    if (index !== item.next) throw attachmentError("BAD_PARAMS", `expected chunk ${item.next}`);
    let data: Uint8Array;
    try {
      data = fromBase64Url(text(params, "data", CHUNK_TEXT) as string);
    } catch {
      throw attachmentError("BAD_PARAMS", "data must be base64url");
    }
    const want = Math.min(CHUNK_BYTES, item.bytes - item.received);
    if (data.length !== want) throw attachmentError("BAD_PARAMS", `chunk ${index} must hold ${want} bytes`);
    try {
      writeSync(item.fd, data);
    } catch (error) {
      this.dropUpload(item);
      throw attachmentError("FAILED", (error as Error)?.message ?? "could not write attachment chunk");
    }
    item.received += data.length;
    item.next += 1;
    return { received: item.received, paceMs: paceFor(attachmentLink(caller)) };
  }

  done(params: Params, caller: AttachmentCaller) {
    const item = this.findUpload(params, caller);
    if (item.received !== item.bytes) {
      throw attachmentError("BAD_PARAMS", `only ${item.received} of ${item.bytes} bytes arrived`);
    }
    this.uploads.delete(item.id);
    quietly(() => closeSync(item.fd));

    const ts = this.now();
    const generated = `${formatAttachmentStamp(ts)}-${randomHex(8)}${item.ext}`;
    const finalPath = assertInsideRoot(this.rootDir, join(item.sessionDir, generated));
    try {
      renameSync(item.part, finalPath);
    } catch (error) {
      quietly(() => rmSync(item.part, { force: true }));
      throw attachmentError("FAILED", (error as Error)?.message ?? "could not finalize temporary attachment");
    }
    const attId = `att-${toBase64Url(randomBytes(12))}`;
    const stored: StoredAttachment = {
      id: attId,
      deviceId: item.deviceId,
      provider: item.provider,
      sessionId: item.sessionId,
      path: finalPath,
      name: item.displayName,
      mime: item.mime,
      kind: item.kind,
      bytes: item.bytes,
      createdAt: ts,
    };
    this.ready.set(attId, stored);
    return {
      attachment: { id: stored.id, name: stored.name, bytes: stored.bytes, kind: stored.kind },
      item: { id: stored.id, name: stored.name, size: stored.bytes },
    };
  }

  cancel(params: Params, caller: AttachmentCaller) {
    const id = text(params, "upload", 64) as string;
    const item = this.uploads.get(id);
    if (item && item.deviceId === caller.deviceId) this.dropUpload(item);
    return { cancelled: true };
  }

  resolveForPrompt(deviceId: string, ref: Ref, refs: readonly { id: string }[]): StoredAttachment[] {
    if (refs.length > ATTACHMENT_MAX_PER_PROMPT) {
      throw new ParamError(`at most ${ATTACHMENT_MAX_PER_PROMPT} attachments per prompt`);
    }
    const resolved: StoredAttachment[] = [];
    for (const item of refs) {
      const stored = this.ready.get(item.id);
      if (!stored || stored.deviceId !== deviceId || stored.provider !== ref.provider || stored.sessionId !== ref.sessionId) {
        throw attachmentError("ATTACHMENT_NOT_FOUND", "attachment was not found for this phone and session");
      }
      assertInsideRoot(this.rootDir, stored.path);
      if (!existsSync(stored.path)) {
        this.ready.delete(item.id);
        throw attachmentError("ATTACHMENT_EXPIRED", "attachment file expired on the computer");
      }
      resolved.push(stored);
    }
    return resolved;
  }

  sweepUploads(): void {
    const cutoff = this.now() - IDLE_MS;
    for (const item of [...this.uploads.values()]) {
      if (item.touched < cutoff) this.dropUpload(item);
    }
  }

  sweep(): void {
    this.sweepUploads();
    this.sweepExpiredFiles();
  }

  stop(): void {
    for (const item of [...this.uploads.values()]) this.dropUpload(item);
  }
}
