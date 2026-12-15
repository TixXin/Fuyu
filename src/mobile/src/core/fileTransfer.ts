import { fromBase64Url, toBase64Url } from "./client.ts";

export type ShelfCall = (method: string, params?: Record<string, unknown>) => Promise<unknown>;
export type Progress = (done: number, total: number) => void;
export type Source = { name: string; bytes: number; read(offset: number, length: number): Promise<Uint8Array>; close?(): void };
export type Sink = { write(bytes: Uint8Array): Promise<void>; finish(): Promise<string>; abort(): void };
export type Abort = { aborted: boolean };
export type Wait = (ms: number) => Promise<void>;
export type Sent = { id: string; name: string; size: number } | null;
export type Fetched = { name: string; bytes: number; uri: string };
export type FetchMethods = { open: string; chunk: string; done: string };
export type SendMethods = { start: string; chunk: string; done: string; cancel: string };

const SHELF_FETCH: FetchMethods = { open: "fetch", chunk: "fetchChunk", done: "fetchDone" };
const SHELF_SEND: SendMethods = { start: "put", chunk: "putChunk", done: "putDone", cancel: "putCancel" };

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const whole = (value: unknown) => (typeof value === "number" && Number.isInteger(value) && value >= 0 ? value : null);
const sleep: Wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function transferError(code: string, message = code): Error {
  return Object.assign(new Error(message), { code });
}

function stopIfAborted(abort: Abort | undefined) {
  if (abort?.aborted) throw transferError("CANCELLED");
}

function readStart(value: unknown, key: "upload" | "transfer") {
  if (!isObject(value) || typeof value[key] !== "string") throw transferError("FAILED", "bad start");
  const chunkBytes = whole(value.chunkBytes);
  const chunks = whole(value.chunks);
  if (!chunkBytes || chunks === null) throw transferError("FAILED", "bad start");
  return { id: value[key] as string, chunkBytes, chunks, paceMs: whole(value.paceMs) ?? 0, name: typeof value.name === "string" ? value.name : "", bytes: whole(value.bytes) ?? 0 };
}

const paceOf = (value: unknown, fallback: number) => (isObject(value) ? whole(value.paceMs) ?? fallback : fallback);

export function shelfLimit(value: unknown): number | null {
  return isObject(value) ? whole(value.maxBytes) : null;
}

export function sizeText(bytes: number, lang: "zh" | "en"): string {
  if (bytes < 1024) return lang === "zh" ? `${bytes} 字节` : `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 ? Math.round(value) : Math.round(value * 10) / 10} ${units[unit]}`;
}

export async function sendFile(
  call: ShelfCall,
  source: Source,
  options: { onProgress?: Progress; abort?: Abort; wait?: Wait; now?: () => number; methods?: SendMethods; startParams?: Record<string, unknown> } = {},
): Promise<Sent> {
  const { onProgress, abort, wait = sleep, now = Date.now, methods = SHELF_SEND, startParams } = options;
  let start: ReturnType<typeof readStart>;
  try {
    stopIfAborted(abort);
    start = readStart(await call(methods.start, startParams ?? { name: source.name, bytes: source.bytes }), "upload");
  } catch (error) {
    source.close?.();
    throw error;
  }
  let pace = start.paceMs;
  try {
    for (let index = 0; index < start.chunks; index += 1) {
      stopIfAborted(abort);
      const began = now();
      const offset = index * start.chunkBytes;
      const data = await source.read(offset, Math.min(start.chunkBytes, source.bytes - offset));
      pace = paceOf(await call(methods.chunk, { upload: start.id, index, data: toBase64Url(data) }), pace);
      onProgress?.(offset + data.length, source.bytes);
      if (index < start.chunks - 1 && pace > 0) await wait(Math.max(0, pace - (now() - began)));
    }
    stopIfAborted(abort);
    const done = await call(methods.done, { upload: start.id });
    const item = isObject(done) && isObject(done.item) ? done.item : null;
    return item && typeof item.id === "string" ? { id: item.id, name: typeof item.name === "string" ? item.name : source.name, size: whole(item.size) ?? source.bytes } : null;
  } catch (error) {
    void call(methods.cancel, { upload: start.id }).catch(() => undefined);
    throw error;
  } finally {
    source.close?.();
  }
}

export async function fetchFile(call: ShelfCall, id: string, open: (name: string, bytes: number) => Promise<Sink>, options: { onProgress?: Progress; abort?: Abort; wait?: Wait; now?: () => number; methods?: FetchMethods } = {}): Promise<Fetched> {
  const { onProgress, abort, wait = sleep, now = Date.now, methods = SHELF_FETCH } = options;
  stopIfAborted(abort);
  const start = readStart(await call(methods.open, { id }), "transfer");
  let sink: Sink | null = null;
  try {
    sink = await open(start.name, start.bytes);
    let pace = start.paceMs;
    let received = 0;
    for (let index = 0; index < start.chunks; index += 1) {
      stopIfAborted(abort);
      const began = now();
      const reply = await call(methods.chunk, { transfer: start.id, index });
      if (!isObject(reply) || typeof reply.data !== "string") throw transferError("FAILED", "bad chunk");
      const data = fromBase64Url(reply.data);
      await sink.write(data);
      received += data.length;
      pace = paceOf(reply, pace);
      onProgress?.(received, start.bytes);
      if (index < start.chunks - 1 && pace > 0) await wait(Math.max(0, pace - (now() - began)));
    }
    if (received !== start.bytes) throw transferError("FAILED", "the file changed while it was sent");
    stopIfAborted(abort);
    return { name: start.name, bytes: start.bytes, uri: await sink.finish() };
  } catch (error) {
    sink?.abort();
    throw error;
  } finally {
    void call(methods.done, { transfer: start.id }).catch(() => undefined);
  }
}

export type TransferErrorKey = "filesTooLarge" | "filesNotGranted" | "filesGone" | "filesFolderErr" | "filesBusy" | "filesOld" | "filesOffline" | "filesFailed";

export function transferErrorKey(code: string): TransferErrorKey {
  if (code === "TOO_LARGE") return "filesTooLarge";
  if (code === "NOT_GRANTED") return "filesNotGranted";
  if (code === "NOT_FOUND") return "filesGone";
  if (code === "IS_FOLDER") return "filesFolderErr";
  if (code === "BUSY" || code === "RATE_LIMITED") return "filesBusy";
  if (code === "NOT_DECLARED" || code === "METHOD_NOT_FOUND" || code === "UNKNOWN_METHOD") return "filesOld";
  if (code === "NO_LINK" || code === "TIMEOUT" || code === "CLOSED") return "filesOffline";
  return "filesFailed";
}
