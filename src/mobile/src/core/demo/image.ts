const CRC_TABLE = new Uint32Array(256);
for (let n = 0; n < 256; n += 1) {
  let value = n;
  for (let bit = 0; bit < 8; bit += 1) value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  CRC_TABLE[n] = value >>> 0;
}

const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

export function bytesToBase64(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i];
    const b = i + 1 < bytes.length ? bytes[i + 1] : 0;
    const c = i + 2 < bytes.length ? bytes[i + 2] : 0;
    const n = (a << 16) | (b << 8) | c;
    out += B64[(n >>> 18) & 63];
    out += B64[(n >>> 12) & 63];
    out += i + 1 < bytes.length ? B64[(n >>> 6) & 63] : "=";
    out += i + 2 < bytes.length ? B64[n & 63] : "=";
  }
  return out;
}

export function utf8Bytes(text: string): Uint8Array {
  if (typeof TextEncoder !== "undefined") return new TextEncoder().encode(text);
  const out: number[] = [];
  for (let i = 0; i < text.length; i += 1) {
    const code = text.charCodeAt(i);
    if (code < 0x80) out.push(code);
    else if (code < 0x800) out.push(0xc0 | (code >> 6), 0x80 | (code & 63));
    else out.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
  }
  return new Uint8Array(out);
}

function u32be(view: DataView, offset: number, value: number) {
  view.setUint32(offset, value >>> 0, false);
}

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i += 1) crc = CRC_TABLE[(crc ^ bytes[i]) & 255] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

function adler32(bytes: Uint8Array): number {
  let s1 = 1;
  let s2 = 0;
  for (let i = 0; i < bytes.length; i += 1) {
    s1 = (s1 + bytes[i]) % 65521;
    s2 = (s2 + s1) % 65521;
  }
  return ((s2 << 16) | s1) >>> 0;
}

function makeChunk(type: string, body: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + body.length);
  const view = new DataView(out.buffer);
  u32be(view, 0, body.length);
  for (let i = 0; i < 4; i += 1) out[4 + i] = type.charCodeAt(i);
  out.set(body, 8);
  u32be(view, 8 + body.length, crc32(out.subarray(4, 8 + body.length)));
  return out;
}

function zlibStore(raw: Uint8Array): Uint8Array {
  const maxBlock = 65535;
  const blocks = Math.max(1, Math.ceil(raw.length / maxBlock));
  const out = new Uint8Array(2 + raw.length + blocks * 5 + 4);
  out[0] = 0x78;
  out[1] = 0x01;
  let pos = 2;
  for (let offset = 0; offset < raw.length || offset === 0; offset += maxBlock) {
    const len = Math.min(maxBlock, raw.length - offset);
    const last = offset + len >= raw.length ? 1 : 0;
    out[pos++] = last;
    out[pos++] = len & 0xff;
    out[pos++] = (len >>> 8) & 0xff;
    const nlen = ~len & 0xffff;
    out[pos++] = nlen & 0xff;
    out[pos++] = (nlen >>> 8) & 0xff;
    if (len > 0) {
      out.set(raw.subarray(offset, offset + len), pos);
      pos += len;
    }
    if (last) break;
  }
  u32be(new DataView(out.buffer), pos, adler32(raw));
  return out;
}

function buildIndexedPng(width: number, height: number, palette: readonly [number, number, number][], pixelAt: (x: number, y: number) => number): Uint8Array {
  const raw = new Uint8Array(height * (width + 1));
  for (let y = 0; y < height; y += 1) {
    const row = y * (width + 1);
    raw[row] = 0;
    for (let x = 0; x < width; x += 1) raw[row + 1 + x] = pixelAt(x, y);
  }
  const ihdr = new Uint8Array(13);
  const ihdrView = new DataView(ihdr.buffer);
  u32be(ihdrView, 0, width);
  u32be(ihdrView, 4, height);
  ihdr[8] = 8;
  ihdr[9] = 3;
  const plte = new Uint8Array(palette.length * 3);
  for (let i = 0; i < palette.length; i += 1) {
    plte[i * 3] = palette[i][0];
    plte[i * 3 + 1] = palette[i][1];
    plte[i * 3 + 2] = palette[i][2];
  }
  const sig = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
  const chunks = [sig, makeChunk("IHDR", ihdr), makeChunk("PLTE", plte), makeChunk("IDAT", zlibStore(raw)), makeChunk("IEND", new Uint8Array(0))];
  const total = chunks.reduce((sum, part) => sum + part.length, 0);
  const png = new Uint8Array(total);
  let at = 0;
  for (const part of chunks) {
    png.set(part, at);
    at += part.length;
  }
  return png;
}

const WINDOW_PALETTE: [number, number, number][] = [
  [24, 28, 36],
  [40, 46, 58],
  [79, 143, 247],
  [234, 238, 245],
  [76, 195, 138],
];

const CARD_PALETTE: [number, number, number][] = [
  [242, 240, 234],
  [222, 228, 240],
  [47, 134, 214],
  [31, 157, 107],
  [28, 30, 36],
];

let cachedWindow: Uint8Array | null = null;
let cachedClip: Uint8Array | null = null;

export function demoWindowPng(): { bytes: Uint8Array; base64: string; width: number; height: number } {
  const width = 160;
  const height = 100;
  cachedWindow ??= buildIndexedPng(width, height, WINDOW_PALETTE, (x, y) => {
    if (y < 14) {
      if (y >= 4 && y <= 9 && x >= 8 && x <= 13) return 4;
      if (y >= 4 && y <= 9 && x >= 18 && x <= 23) return 2;
      return 1;
    }
    if (x >= 8 && x < 152 && y >= 20 && y < 38) return 1;
    if (x >= 112 && x < 144 && y >= 26 && y < 32) return 3;
    if (y >= 44 && y < 88) {
      const col = Math.floor((x - 8) / 36);
      const row = Math.floor((y - 44) / 22);
      const lx = (x - 8) % 36;
      const ly = (y - 44) % 22;
      if (col >= 0 && col < 4 && row >= 0 && row < 2 && lx >= 2 && lx < 32 && ly >= 2 && ly < 18) {
        return col === 3 ? 2 : 1;
      }
    }
    return 0;
  });
  return { bytes: cachedWindow, base64: bytesToBase64(cachedWindow), width, height };
}

export function demoClipPng(): { bytes: Uint8Array; base64: string; width: number; height: number } {
  const width = 160;
  const height = 90;
  cachedClip ??= buildIndexedPng(width, height, CARD_PALETTE, (x, y) => {
    if (x < 10 || x >= 150 || y < 10 || y >= 80) return 0;
    if (y < 24) return 4;
    if (x >= 20 && x < 68 && y >= 34 && y < 68) return 2;
    if (x >= 78 && x < 140 && y >= 36 && y < 44) return 4;
    if (x >= 78 && x < 126 && y >= 50 && y < 56) return 3;
    if (x >= 78 && x < 118 && y >= 62 && y < 68) return 2;
    return 1;
  });
  return { bytes: cachedClip, base64: bytesToBase64(cachedClip), width, height };
}
