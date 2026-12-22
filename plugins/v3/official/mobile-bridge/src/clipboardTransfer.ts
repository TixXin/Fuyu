import { fromBase64Url, randomBytes, toBase64Url } from "../../../../../packages/mobile-client/src/index.mjs";
import { integer, text } from "./model.ts";
import { CHUNK_BYTES, IDLE_MS, MAX_PER_DEVICE, paceFor } from "./shelfTransfer.ts";
import { surfaceError, type SurfaceCaller } from "./surfaces.ts";

type Params = Record<string, unknown>;
type Picture = { id: string; mime: string; width: number; height: number; data: string };
export type LoadOriginal = (id: string, maxBytes: number) => Promise<Picture>;

interface Original {
  id: string;
  deviceId: string;
  data: Uint8Array;
  touched: number;
}

export const MAX_OPEN_ORIGINAL_BYTES = 40 * 1024 * 1024;

const EXTENSIONS: Record<string, string> = { "image/jpeg": "jpg", "image/png": "png" };

const crowded = () => surfaceError("BUSY", "too many clipboard images are being sent right now; try again in a minute");
const closed = () => surfaceError("UNAVAILABLE", "phone access was turned off on the computer");
const gone = () => surfaceError("NOT_FOUND", "that transfer is over or belongs to another phone");

export class ClipboardOriginals {
  readonly open = new Map<string, Original>();
  private readonly loading: string[] = [];
  private stopped = false;
  private turn: Promise<unknown> = Promise.resolve();
  private readonly load: LoadOriginal;
  private readonly limit: (link: string | null) => number;
  private readonly now: () => number;

  constructor(load: LoadOriginal, limit: (link: string | null) => number, now: () => number = Date.now) {
    this.load = load;
    this.limit = limit;
    this.now = now;
  }

  private find(params: Params, caller: SurfaceCaller): Original {
    const found = this.open.get(text(params, "transfer", 64) as string);
    if (!found || found.deviceId !== caller.deviceId) throw gone();
    const limit = this.limit(caller.link);
    if (found.data.length > limit) {
      this.open.delete(found.id);
      throw surfaceError("TOO_LARGE", `the image is over ${limit} bytes for this connection; connect on the same network to fetch it`);
    }
    found.touched = this.now();
    return found;
  }

  async start(params: Params, caller: SurfaceCaller) {
    const id = text(params, "id", 128) as string;
    this.sweep();
    const held = [...this.open.values()].map((item) => item.deviceId).concat(this.loading);
    if (held.filter((deviceId) => deviceId === caller.deviceId).length >= MAX_PER_DEVICE) {
      throw surfaceError("BUSY", `at most ${MAX_PER_DEVICE} transfers per phone at once`);
    }
    this.loading.push(caller.deviceId);
    const mine = this.turn.then(() => this.fetch(id, caller));
    this.turn = mine.catch(() => null);
    try {
      return await mine;
    } finally {
      this.loading.splice(this.loading.indexOf(caller.deviceId), 1);
    }
  }

  private async fetch(id: string, caller: SurfaceCaller) {
    if (this.stopped) throw closed();
    this.sweep();
    if (this.openBytes() >= MAX_OPEN_ORIGINAL_BYTES) throw crowded();
    const picture = await this.load(id, this.limit(caller.link));
    if (this.stopped) throw closed();
    let data: Uint8Array;
    try {
      data = fromBase64Url(picture.data);
    } catch {
      throw surfaceError("FAILED", "the clipboard image could not be read");
    }
    if (this.openBytes() + data.length > MAX_OPEN_ORIGINAL_BYTES) throw crowded();
    const transfer = toBase64Url(randomBytes(12));
    this.open.set(transfer, { id: transfer, deviceId: caller.deviceId, data, touched: this.now() });
    const name = `clipboard-${picture.id.slice(0, 12)}.${EXTENSIONS[picture.mime] ?? "png"}`;
    return { transfer, id: picture.id, name, mime: picture.mime, width: picture.width, height: picture.height, bytes: data.length, chunkBytes: CHUNK_BYTES, chunks: Math.ceil(data.length / CHUNK_BYTES), paceMs: paceFor(caller.link) };
  }

  chunk(params: Params, caller: SurfaceCaller) {
    const item = this.find(params, caller);
    const last = Math.max(0, Math.ceil(item.data.length / CHUNK_BYTES) - 1);
    const index = integer(params, "index", 0, last) as number;
    return { index, data: toBase64Url(item.data.subarray(index * CHUNK_BYTES, (index + 1) * CHUNK_BYTES)), paceMs: paceFor(caller.link) };
  }

  done(params: Params, caller: SurfaceCaller) {
    const item = this.open.get(text(params, "transfer", 64) as string);
    if (item && item.deviceId === caller.deviceId) this.open.delete(item.id);
    return { done: true };
  }

  openBytes(): number {
    let total = 0;
    for (const item of this.open.values()) total += item.data.length;
    return total;
  }

  sweep(): void {
    const cutoff = this.now() - IDLE_MS;
    for (const item of [...this.open.values()]) if (item.touched < cutoff) this.open.delete(item.id);
  }

  stop(): void {
    this.stopped = true;
    this.open.clear();
  }
}
