import { closeSync, existsSync, mkdirSync, openSync, readdirSync, readSync, renameSync, rmSync, statSync, writeSync } from "node:fs";
import { join } from "node:path";
import { fromBase64Url, randomBytes, toBase64Url } from "../../../../../packages/mobile-client/src/index.mjs";
import { integer, text } from "./model.ts";
import { surfaceError, type SurfaceCaller } from "./surfaces.ts";

export const CHUNK_BYTES = 64 * 1024;
export const DIRECT_FILE_BYTES = 100 * 1024 * 1024;
export const RELAY_FILE_BYTES = 3 * 1024 * 1024;
export const RELAY_PACE_MS = 2400;
export const IDLE_MS = 60_000;
export const MAX_PER_DEVICE = 3;
const PART = ".part-";
const CHUNK_TEXT = Math.ceil((CHUNK_BYTES * 4) / 3) + 4;
const UNSAFE = /[\u0000-\u001f\u007f<>:"/\\|?*]/g;
const RESERVED = /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i;

type Params = Record<string, unknown>;
type ShelfEntry = { id: string; path: string; name: string; isDir: boolean; size: number; addedAt: number; pinned: boolean; missing: boolean };

export interface ShelfFileClient {
  list(): Promise<{ items: ShelfEntry[] }>;
  add(params: { paths: string[] }): Promise<{ items: ShelfEntry[] }>;
}

export interface ShelfNotices {
  receiving(id: string, device: string, name: string, progress: number): void;
  received(id: string, device: string, name: string): void;
  dropped(id: string): void;
}

interface Upload {
  id: string;
  deviceId: string;
  device: string;
  name: string;
  bytes: number;
  received: number;
  next: number;
  shown: number;
  fd: number;
  part: string;
  touched: number;
}

interface Download {
  id: string;
  deviceId: string;
  bytes: number;
  fd: number;
  touched: number;
}

const direct = (link: string | null) => link === "lan" || link === "tailscale";

export function fileLimit(link: string | null): number {
  return direct(link) ? DIRECT_FILE_BYTES : RELAY_FILE_BYTES;
}

export function paceFor(link: string | null): number {
  return direct(link) ? 0 : RELAY_PACE_MS;
}

export function safeName(name: string): string {
  const last = name.split(/[\\/]/).pop() ?? "";
  let clean = last.replace(UNSAFE, "_").trim().replace(/^[.\s]+|[.\s]+$/g, "");
  if (!clean) clean = "file";
  if (RESERVED.test(clean)) clean = `_${clean}`;
  if (clean.length <= 120) return clean;
  const dot = clean.lastIndexOf(".");
  const ext = dot > 0 && clean.length - dot <= 16 ? clean.slice(dot) : "";
  return clean.slice(0, 120 - ext.length) + ext;
}

export function freePath(dir: string, name: string, exists: (path: string) => boolean = existsSync): string {
  if (!exists(join(dir, name))) return join(dir, name);
  const dot = name.lastIndexOf(".");
  const [base, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
  for (let n = 2; ; n += 1) {
    const candidate = join(dir, `${base} (${n})${ext}`);
    if (!exists(candidate)) return candidate;
  }
}

export function phoneFile({ id, name, isDir, size, addedAt, pinned, missing }: ShelfEntry) {
  return { id, name, isDir, size, addedAt, pinned, missing };
}

const tooLarge = (limit: number) => surfaceError("TOO_LARGE", `files over ${limit} bytes cannot go over this connection; connect on the same network to move them`);
const gone = () => surfaceError("NOT_FOUND", "that transfer is over or belongs to another phone");
const busy = () => surfaceError("BUSY", `at most ${MAX_PER_DEVICE} transfers per phone at once`);
const failed = (error: unknown, fallback: string) => surfaceError("FAILED", (error as Error)?.message ?? fallback);

function quietly(run: () => void) {
  try {
    run();
  } catch {
    return;
  }
}

export class ShelfTransfers {
  readonly uploads = new Map<string, Upload>();
  readonly downloads = new Map<string, Download>();
  readonly dir: string;
  private readonly shelf: ShelfFileClient;
  private readonly notices: ShelfNotices;
  private readonly now: () => number;

  constructor(dir: string, shelf: ShelfFileClient, notices: ShelfNotices, now: () => number = Date.now) {
    this.dir = dir;
    this.shelf = shelf;
    this.notices = notices;
    this.now = now;
    quietly(() => {
      for (const entry of readdirSync(dir)) if (entry.startsWith(PART)) rmSync(join(dir, entry), { force: true });
    });
  }

  private count(deviceId: string): number {
    return [...this.uploads.values(), ...this.downloads.values()].filter((item) => item.deviceId === deviceId).length;
  }

  private find<T extends { deviceId: string; bytes: number; touched: number }>(table: Map<string, T>, id: string, caller: SurfaceCaller, drop: (item: T) => void): T {
    const found = table.get(id);
    if (!found || found.deviceId !== caller.deviceId) throw gone();
    if (found.bytes > fileLimit(caller.link)) {
      drop(found);
      throw tooLarge(fileLimit(caller.link));
    }
    found.touched = this.now();
    return found;
  }

  private dropUpload = (item: Upload) => {
    this.uploads.delete(item.id);
    quietly(() => closeSync(item.fd));
    quietly(() => rmSync(item.part, { force: true }));
    this.notices.dropped(item.id);
  };

  private dropDownload = (item: Download) => {
    this.downloads.delete(item.id);
    quietly(() => closeSync(item.fd));
  };

  put(params: Params, caller: SurfaceCaller) {
    const name = safeName(text(params, "name", 255) as string);
    const bytes = integer(params, "bytes", 0, Number.MAX_SAFE_INTEGER) as number;
    const limit = fileLimit(caller.link);
    if (bytes > limit) throw tooLarge(limit);
    if (this.count(caller.deviceId) >= MAX_PER_DEVICE) throw busy();
    const id = toBase64Url(randomBytes(12));
    const part = join(this.dir, `${PART}${id}`);
    let fd: number;
    try {
      mkdirSync(this.dir, { recursive: true });
      fd = openSync(part, "w");
    } catch (error) {
      throw failed(error, "could not make room for the file");
    }
    this.uploads.set(id, { id, deviceId: caller.deviceId, device: caller.name, name, bytes, received: 0, next: 0, shown: 0, fd, part, touched: this.now() });
    this.notices.receiving(id, caller.name, name, 0);
    return { upload: id, chunkBytes: CHUNK_BYTES, chunks: Math.ceil(bytes / CHUNK_BYTES), paceMs: paceFor(caller.link) };
  }

  putChunk(params: Params, caller: SurfaceCaller) {
    const item = this.find(this.uploads, text(params, "upload", 64) as string, caller, this.dropUpload);
    const index = integer(params, "index", 0, Number.MAX_SAFE_INTEGER) as number;
    if (index !== item.next) throw surfaceError("BAD_PARAMS", `expected chunk ${item.next}`);
    let data: Uint8Array;
    try {
      data = fromBase64Url(text(params, "data", CHUNK_TEXT) as string);
    } catch {
      throw surfaceError("BAD_PARAMS", "data must be base64url");
    }
    const want = Math.min(CHUNK_BYTES, item.bytes - item.received);
    if (data.length !== want) throw surfaceError("BAD_PARAMS", `chunk ${index} must hold ${want} bytes`);
    try {
      writeSync(item.fd, data);
    } catch (error) {
      this.dropUpload(item);
      throw failed(error, "could not write the file");
    }
    item.received += data.length;
    item.next += 1;
    const progress = item.bytes ? item.received / item.bytes : 1;
    if (progress - item.shown >= 0.1) {
      item.shown = progress;
      this.notices.receiving(item.id, item.device, item.name, progress);
    }
    return { received: item.received, paceMs: paceFor(caller.link) };
  }

  async putDone(params: Params, caller: SurfaceCaller) {
    const item = this.find(this.uploads, text(params, "upload", 64) as string, caller, this.dropUpload);
    if (item.received !== item.bytes) throw surfaceError("BAD_PARAMS", `only ${item.received} of ${item.bytes} bytes arrived`);
    this.uploads.delete(item.id);
    quietly(() => closeSync(item.fd));
    const path = freePath(this.dir, item.name);
    try {
      renameSync(item.part, path);
      const { items } = await this.shelf.add({ paths: [path] });
      const added = items.find((entry) => entry.path === path);
      this.notices.received(item.id, item.device, item.name);
      return { item: added ? phoneFile(added) : null };
    } catch (error) {
      quietly(() => rmSync(item.part, { force: true }));
      this.notices.dropped(item.id);
      throw failed(error, "could not put the file on the shelf");
    }
  }

  putCancel(params: Params, caller: SurfaceCaller) {
    const item = this.uploads.get(text(params, "upload", 64) as string);
    if (item && item.deviceId === caller.deviceId) this.dropUpload(item);
    return { cancelled: true };
  }

  async fetch(params: Params, caller: SurfaceCaller) {
    const id = text(params, "id", 128) as string;
    const { items } = await this.shelf.list();
    const entry = items.find((item) => item.id === id);
    if (!entry || entry.missing) throw surfaceError("NOT_FOUND", "that file is no longer on the shelf");
    if (entry.isDir) throw surfaceError("IS_FOLDER", "folders cannot be sent to the phone");
    let stat: { size: number; isDirectory(): boolean };
    try {
      stat = statSync(entry.path);
    } catch {
      throw surfaceError("NOT_FOUND", "that file is no longer on the computer");
    }
    if (stat.isDirectory()) throw surfaceError("IS_FOLDER", "folders cannot be sent to the phone");
    const limit = fileLimit(caller.link);
    if (stat.size > limit) throw tooLarge(limit);
    if (this.count(caller.deviceId) >= MAX_PER_DEVICE) throw busy();
    let fd: number;
    try {
      fd = openSync(entry.path, "r");
    } catch (error) {
      throw failed(error, "could not open the file");
    }
    const transfer = toBase64Url(randomBytes(12));
    this.downloads.set(transfer, { id: transfer, deviceId: caller.deviceId, bytes: stat.size, fd, touched: this.now() });
    return { transfer, name: entry.name, bytes: stat.size, chunkBytes: CHUNK_BYTES, chunks: Math.ceil(stat.size / CHUNK_BYTES), paceMs: paceFor(caller.link) };
  }

  fetchChunk(params: Params, caller: SurfaceCaller) {
    const item = this.find(this.downloads, text(params, "transfer", 64) as string, caller, this.dropDownload);
    const last = Math.max(0, Math.ceil(item.bytes / CHUNK_BYTES) - 1);
    const index = integer(params, "index", 0, last) as number;
    const buffer = new Uint8Array(Math.max(0, Math.min(CHUNK_BYTES, item.bytes - index * CHUNK_BYTES)));
    let read: number;
    try {
      read = buffer.length ? readSync(item.fd, buffer, 0, buffer.length, index * CHUNK_BYTES) : 0;
    } catch (error) {
      this.dropDownload(item);
      throw failed(error, "could not read the file");
    }
    return { index, data: toBase64Url(buffer.subarray(0, read)), paceMs: paceFor(caller.link) };
  }

  fetchDone(params: Params, caller: SurfaceCaller) {
    const item = this.downloads.get(text(params, "transfer", 64) as string);
    if (item && item.deviceId === caller.deviceId) this.dropDownload(item);
    return { done: true };
  }

  sweep(): void {
    const cutoff = this.now() - IDLE_MS;
    for (const item of [...this.uploads.values()]) if (item.touched < cutoff) this.dropUpload(item);
    for (const item of [...this.downloads.values()]) if (item.touched < cutoff) this.dropDownload(item);
  }

  stop(): void {
    for (const item of [...this.uploads.values()]) this.dropUpload(item);
    for (const item of [...this.downloads.values()]) this.dropDownload(item);
  }
}
