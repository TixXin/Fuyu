import { fromBase64Url } from "./client.ts";
import { transferError, type Source } from "./fileTransfer.ts";
import { isValidCacheKey, utf8Bytes } from "./localCacheCrypto.ts";

export const ATTACHMENT_MAGIC = new Uint8Array([0x46, 0x59, 0x41, 0x54, 0x54, 0x31, 0x00, 0x01]);
export const ATTACHMENT_HEADER_BYTES = 20;
export const ATTACHMENT_DEFAULT_CHUNK_BYTES = 256 * 1024;
const MIN_CHUNK_BYTES = 1024;
const MAX_CHUNK_BYTES = 4 * 1024 * 1024;
const IV_BYTES = 12;
const TAG_BYTES = 16;
const FRAME_OVERHEAD = IV_BYTES + TAG_BYTES;
const KEY_BYTES = 32;

export type RawByteReader = {
  bytes: number;
  read(offset: number, length: number): Promise<Uint8Array>;
  close?(): void;
};

export type RawByteWriter = {
  write(bytes: Uint8Array): Promise<void>;
  close?(): void;
};

function subtleApi(): SubtleCrypto {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) throw transferError("FAILED", "WebCrypto subtle API is not available");
  return subtle;
}

function toArrayBufferView(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(new ArrayBuffer(bytes.byteLength));
  out.set(bytes);
  return out;
}

async function importAesKey(keyBase64Url: string, usage: KeyUsage[]): Promise<CryptoKey> {
  if (!isValidCacheKey(keyBase64Url)) throw transferError("LOCAL_FILE_MISSING", "invalid attachment encryption key");
  const raw = fromBase64Url(keyBase64Url);
  if (raw.byteLength !== KEY_BYTES) throw transferError("LOCAL_FILE_MISSING", "invalid attachment encryption key");
  return subtleApi().importKey("raw", toArrayBufferView(raw), { name: "AES-GCM" }, false, usage);
}

function chunkAad(attachmentId: string, chunkIndex: number, isFinal: boolean, plainBytes: number): Uint8Array<ArrayBuffer> {
  return utf8Bytes(`fuyu-outbox-att/v1|${attachmentId}|${chunkIndex}|${isFinal ? 1 : 0}|${plainBytes}`);
}

export function isEncryptedAttachmentHeader(bytes: Uint8Array): boolean {
  if (bytes.byteLength < ATTACHMENT_MAGIC.byteLength) return false;
  for (let i = 0; i < ATTACHMENT_MAGIC.byteLength; i += 1) {
    if (bytes[i] !== ATTACHMENT_MAGIC[i]) return false;
  }
  return true;
}

export function expectedEncryptedSize(plainBytes: number, chunkBytes = ATTACHMENT_DEFAULT_CHUNK_BYTES): number {
  if (plainBytes === 0) return ATTACHMENT_HEADER_BYTES + FRAME_OVERHEAD;
  const chunks = Math.ceil(plainBytes / chunkBytes);
  return ATTACHMENT_HEADER_BYTES + chunks * FRAME_OVERHEAD + plainBytes;
}

function encodeHeader(chunkBytes: number, plainBytes: number): Uint8Array {
  const header = new Uint8Array(ATTACHMENT_HEADER_BYTES);
  header.set(ATTACHMENT_MAGIC, 0);
  const view = new DataView(header.buffer);
  view.setUint32(8, chunkBytes, false);
  const hi = Math.floor(plainBytes / 0x1_0000_0000);
  const lo = plainBytes >>> 0;
  view.setUint32(12, hi, false);
  view.setUint32(16, lo, false);
  return header;
}

function decodeHeader(header: Uint8Array): { chunkBytes: number; plainBytes: number } | null {
  if (header.byteLength < ATTACHMENT_HEADER_BYTES || !isEncryptedAttachmentHeader(header)) return null;
  const view = new DataView(header.buffer, header.byteOffset, header.byteLength);
  const chunkBytes = view.getUint32(8, false);
  const hi = view.getUint32(12, false);
  const lo = view.getUint32(16, false);
  const plainBytes = hi * 0x1_0000_0000 + lo;
  if (chunkBytes < MIN_CHUNK_BYTES || chunkBytes > MAX_CHUNK_BYTES) return null;
  if (!Number.isSafeInteger(plainBytes) || plainBytes < 0) return null;
  return { chunkBytes, plainBytes };
}

async function readExact(reader: RawByteReader, offset: number, length: number): Promise<Uint8Array> {
  if (length <= 0) return new Uint8Array(0);
  const out = new Uint8Array(length);
  let filled = 0;
  while (filled < length) {
    const piece = await reader.read(offset + filled, length - filled);
    if (!piece.byteLength) break;
    out.set(piece.subarray(0, length - filled), filled);
    filled += Math.min(piece.byteLength, length - filled);
  }
  return filled === length ? out : out.subarray(0, filled);
}

export async function encryptAttachmentStream(input: {
  attachmentId: string;
  keyBase64Url: string;
  source: RawByteReader;
  sink: RawByteWriter;
  chunkBytes?: number;
}): Promise<{ plainBytes: number; encryptedBytes: number }> {
  const chunkBytes = input.chunkBytes ?? ATTACHMENT_DEFAULT_CHUNK_BYTES;
  if (!Number.isInteger(chunkBytes) || chunkBytes < MIN_CHUNK_BYTES || chunkBytes > MAX_CHUNK_BYTES) {
    throw transferError("FAILED", "invalid attachment encryption chunk size");
  }
  const plainBytes = input.source.bytes;
  if (!Number.isSafeInteger(plainBytes) || plainBytes < 0) {
    throw transferError("FAILED", "invalid attachment byte length");
  }
  const key = await importAesKey(input.keyBase64Url, ["encrypt"]);
  const subtle = subtleApi();

  await input.sink.write(encodeHeader(chunkBytes, plainBytes));
  let encryptedBytes = ATTACHMENT_HEADER_BYTES;

  const totalChunks = plainBytes === 0 ? 1 : Math.ceil(plainBytes / chunkBytes);
  for (let index = 0; index < totalChunks; index += 1) {
    const offset = index * chunkBytes;
    const expectedLen = plainBytes === 0 ? 0 : Math.min(chunkBytes, plainBytes - offset);
    const plainChunk = expectedLen === 0 ? new Uint8Array(0) : await readExact(input.source, offset, expectedLen);
    if (plainChunk.byteLength !== expectedLen) {
      throw transferError("FAILED", "attachment changed while staging");
    }
    const iv = new Uint8Array(new ArrayBuffer(IV_BYTES));
    globalThis.crypto.getRandomValues(iv);
    const isFinal = index === totalChunks - 1;
    const sealed = new Uint8Array(
      await subtle.encrypt(
        { name: "AES-GCM", iv, additionalData: chunkAad(input.attachmentId, index, isFinal, plainBytes), tagLength: 128 },
        key,
        toArrayBufferView(plainChunk),
      ),
    );
    const frame = new Uint8Array(IV_BYTES + sealed.byteLength);
    frame.set(iv, 0);
    frame.set(sealed, IV_BYTES);
    await input.sink.write(frame);
    encryptedBytes += frame.byteLength;
  }

  return { plainBytes, encryptedBytes };
}

export async function createDecryptedAttachmentSource(input: {
  attachmentId: string;
  name: string;
  keyBase64Url: string | null;
  raw: RawByteReader;
  allowLegacyPlaintext?: boolean;
}): Promise<Source> {
  const probeLen = Math.min(ATTACHMENT_HEADER_BYTES, input.raw.bytes);
  const probe = probeLen > 0 ? await readExact(input.raw, 0, probeLen) : new Uint8Array(0);

  if (!isEncryptedAttachmentHeader(probe)) {
    if (input.allowLegacyPlaintext) {
      return {
        name: input.name,
        bytes: input.raw.bytes,
        read: (offset, length) => input.raw.read(offset, length),
        close: () => input.raw.close?.(),
      };
    }
    input.raw.close?.();
    throw transferError("FAILED", "staged attachment is not encrypted");
  }

  const parsed = decodeHeader(probe);
  if (!parsed || input.raw.bytes !== expectedEncryptedSize(parsed.plainBytes, parsed.chunkBytes)) {
    input.raw.close?.();
    throw transferError("FAILED", "corrupt encrypted attachment");
  }
  if (!input.keyBase64Url || !isValidCacheKey(input.keyBase64Url)) {
    input.raw.close?.();
    throw transferError("LOCAL_FILE_MISSING", "attachment encryption key is unavailable");
  }

  const { chunkBytes, plainBytes } = parsed;
  const fullFrameBytes = chunkBytes + FRAME_OVERHEAD;
  const totalChunks = plainBytes === 0 ? 1 : Math.ceil(plainBytes / chunkBytes);
  const subtle = subtleApi();
  const key = await importAesKey(input.keyBase64Url, ["decrypt"]);
  let cachedIndex = -1;
  let cachedPlain: Uint8Array | null = null;

  async function decryptChunk(index: number): Promise<Uint8Array> {
    if (cachedIndex === index && cachedPlain) return cachedPlain;
    const isFinal = index === totalChunks - 1;
    const expectedPlainLen = plainBytes === 0 ? 0 : Math.min(chunkBytes, plainBytes - index * chunkBytes);
    const frameBytes = expectedPlainLen + FRAME_OVERHEAD;
    const fileOffset = ATTACHMENT_HEADER_BYTES + index * fullFrameBytes;
    const frame = await readExact(input.raw, fileOffset, frameBytes);
    if (frame.byteLength !== frameBytes) {
      throw transferError("FAILED", "corrupt encrypted attachment frame");
    }
    const iv = toArrayBufferView(frame.subarray(0, IV_BYTES));
    const ct = toArrayBufferView(frame.subarray(IV_BYTES));
    let opened: ArrayBuffer;
    try {
      opened = await subtle.decrypt(
        { name: "AES-GCM", iv, additionalData: chunkAad(input.attachmentId, index, isFinal, plainBytes), tagLength: 128 },
        key,
        ct,
      );
    } catch {
      throw transferError("FAILED", "failed to decrypt staged attachment");
    }
    const plain = new Uint8Array(opened);
    if (plain.byteLength !== expectedPlainLen) {
      throw transferError("FAILED", "unexpected decrypted attachment chunk length");
    }
    cachedIndex = index;
    cachedPlain = plain;
    return plain;
  }

  if (plainBytes === 0) {
    try {
      await decryptChunk(0);
    } catch (error) {
      input.raw.close?.();
      throw error;
    }
  }

  return {
    name: input.name,
    bytes: plainBytes,
    async read(offset, length) {
      if (offset < 0 || length <= 0 || offset >= plainBytes) return new Uint8Array(0);
      const end = Math.min(plainBytes, offset + length);
      const totalOut = end - offset;
      const firstChunk = Math.floor(offset / chunkBytes);
      const lastChunk = Math.floor((end - 1) / chunkBytes);
      if (firstChunk === lastChunk) {
        const plain = await decryptChunk(firstChunk);
        const startInChunk = offset - firstChunk * chunkBytes;
        return plain.subarray(startInChunk, startInChunk + totalOut);
      }
      const out = new Uint8Array(totalOut);
      let written = 0;
      for (let index = firstChunk; index <= lastChunk; index += 1) {
        const plain = await decryptChunk(index);
        const chunkStart = index * chunkBytes;
        const sliceStart = Math.max(0, offset - chunkStart);
        const sliceEnd = Math.min(plain.byteLength, end - chunkStart);
        out.set(plain.subarray(sliceStart, sliceEnd), written);
        written += sliceEnd - sliceStart;
      }
      return out;
    },
    close() {
      cachedIndex = -1;
      cachedPlain = null;
      input.raw.close?.();
    },
  };
}
