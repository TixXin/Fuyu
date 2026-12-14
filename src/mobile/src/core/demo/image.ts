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

function encodeIndexedPng(width: number, height: number, palette: readonly [number, number, number][], pixels: Uint8Array): Uint8Array {
  const raw = new Uint8Array(height * (width + 1));
  for (let y = 0; y < height; y += 1) {
    const row = y * (width + 1);
    raw[row] = 0;
    raw.set(pixels.subarray(y * width, (y + 1) * width), row + 1);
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
  const png = new Uint8Array(chunks.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of chunks) {
    png.set(part, at);
    at += part.length;
  }
  return png;
}

const FONT: Record<string, readonly string[]> = {
  "0": ["01110", "10011", "10101", "11001", "10001", "10001", "01110"],
  "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
  "2": ["01110", "10001", "00001", "00110", "01000", "10000", "11111"],
  "3": ["11110", "00001", "00001", "01110", "00001", "00001", "11110"],
  "4": ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
  "5": ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
  "6": ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
  "7": ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
  "8": ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
  "9": ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
  A: ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
  B: ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
  C: ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
  D: ["11100", "10010", "10001", "10001", "10001", "10010", "11100"],
  E: ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
  G: ["01110", "10001", "10000", "10111", "10001", "10001", "01110"],
  H: ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
  I: ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
  K: ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
  L: ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
  M: ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
  N: ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
  O: ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
  P: ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
  R: ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
  S: ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
  T: ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
  U: ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
  W: ["10001", "10001", "10001", "10101", "10101", "11011", "10001"],
  X: ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
  Y: ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
  "+": ["00000", "00100", "00100", "11111", "00100", "00100", "00000"],
  "-": ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
  "*": ["00000", "10101", "01110", "11111", "01110", "10101", "00000"],
  "/": ["00001", "00010", "00010", "00100", "01000", "01000", "10000"],
  "=": ["00000", "00000", "11111", "00000", "11111", "00000", "00000"],
  "%": ["11001", "11010", "00010", "00100", "01000", "01011", "10011"],
  ".": ["00000", "00000", "00000", "00000", "00000", "01100", "01100"],
  ":": ["00000", "01100", "01100", "00000", "01100", "01100", "00000"],
  "$": ["00100", "01111", "10100", "01110", "00101", "11110", "00100"],
  "(": ["00010", "00100", "01000", "01000", "01000", "00100", "00010"],
  ")": ["01000", "00100", "00010", "00010", "00010", "00100", "01000"],
  "_": ["00000", "00000", "00000", "00000", "00000", "00000", "11111"],
  " ": ["00000", "00000", "00000", "00000", "00000", "00000", "00000"],
};

class Canvas {
  readonly pixels: Uint8Array;
  readonly width: number;
  readonly height: number;

  constructor(width: number, height: number, fill = 0) {
    this.width = width;
    this.height = height;
    this.pixels = new Uint8Array(width * height);
    if (fill) this.pixels.fill(fill);
  }

  set(x: number, y: number, color: number) {
    if (x >= 0 && x < this.width && y >= 0 && y < this.height) this.pixels[y * this.width + x] = color;
  }

  rect(x: number, y: number, w: number, h: number, color: number) {
    const x0 = Math.max(0, Math.floor(x));
    const y0 = Math.max(0, Math.floor(y));
    const x1 = Math.min(this.width, Math.floor(x + w));
    const y1 = Math.min(this.height, Math.floor(y + h));
    for (let py = y0; py < y1; py += 1) this.pixels.fill(color, py * this.width + x0, py * this.width + x1);
  }

  rrect(x: number, y: number, w: number, h: number, r: number, color: number) {
    this.rect(x + r, y, w - r * 2, h, color);
    this.rect(x, y + r, w, h - r * 2, color);
    for (let dy = 0; dy < r; dy += 1) {
      for (let dx = 0; dx < r; dx += 1) {
        if ((r - 0.5 - dx) ** 2 + (r - 0.5 - dy) ** 2 <= r * r) {
          this.set(x + dx, y + dy, color);
          this.set(x + w - 1 - dx, y + dy, color);
          this.set(x + dx, y + h - 1 - dy, color);
          this.set(x + w - 1 - dx, y + h - 1 - dy, color);
        }
      }
    }
  }

  circle(cx: number, cy: number, r: number, color: number) {
    for (let dy = -r; dy <= r; dy += 1) {
      for (let dx = -r; dx <= r; dx += 1) {
        if (dx * dx + dy * dy <= r * r) this.set(cx + dx, cy + dy, color);
      }
    }
  }

  text(str: string, x: number, y: number, scale: number, color: number, align: "left" | "center" | "right" = "left") {
    const upper = str.toUpperCase();
    const width = upper.length ? upper.length * 6 * scale - scale : 0;
    let cursor = align === "center" ? Math.round(x - width / 2) : align === "right" ? Math.round(x - width) : Math.round(x);
    for (const ch of upper) {
      const glyph = FONT[ch] ?? FONT[" "];
      for (let row = 0; row < 7; row += 1) {
        for (let col = 0; col < 5; col += 1) {
          if (glyph[row][col] === "1") this.rect(cursor + col * scale, y + row * scale, scale, scale, color);
        }
      }
      cursor += 6 * scale;
    }
  }
}

const CALC_PALETTE: [number, number, number][] = [
  [28, 28, 30],
  [40, 40, 44],
  [58, 58, 62],
  [99, 99, 102],
  [255, 159, 10],
  [245, 245, 247],
  [162, 162, 168],
  [255, 95, 86],
  [255, 189, 46],
  [39, 201, 63],
];

const TERM_PALETTE: [number, number, number][] = [
  [20, 24, 31],
  [34, 40, 50],
  [234, 238, 245],
  [148, 160, 178],
  [76, 195, 138],
  [92, 160, 248],
  [255, 95, 86],
  [255, 189, 46],
  [39, 201, 63],
];

const CARD_PALETTE: [number, number, number][] = [
  [244, 242, 236],
  [255, 255, 255],
  [222, 228, 240],
  [47, 134, 214],
  [31, 157, 107],
  [34, 38, 46],
  [140, 148, 162],
];

function drawCalculator(): { bytes: Uint8Array; width: number; height: number } {
  const width = 240;
  const height = 310;
  const c = new Canvas(width, height, 0);
  c.rect(0, 0, width, 28, 1);
  c.circle(16, 14, 4, 7);
  c.circle(32, 14, 4, 8);
  c.circle(48, 14, 4, 9);
  c.text("CALC", 120, 10, 1, 6, "center");
  c.rrect(12, 34, 216, 68, 8, 1);
  c.text("6 * 7", 216, 44, 1, 6, "right");
  c.text("42", 216, 62, 4, 5, "right");
  const rows: readonly (readonly [string, number, number])[] = [
    ["AC", 3, 1], ["+/-", 3, 1], ["%", 3, 1], ["/", 4, 1],
    ["7", 2, 1], ["8", 2, 1], ["9", 2, 1], ["X", 4, 1],
    ["4", 2, 1], ["5", 2, 1], ["6", 2, 1], ["-", 4, 1],
    ["1", 2, 1], ["2", 2, 1], ["3", 2, 1], ["+", 4, 1],
  ];
  for (let i = 0; i < rows.length; i += 1) {
    const col = i % 4;
    const row = Math.floor(i / 4);
    const x = 12 + col * 56;
    const y = 112 + row * 40;
    const [label, bg] = rows[i];
    c.rrect(x, y, 48, 32, 7, bg);
    c.text(label, x + 24, y + 12, label.length > 2 ? 1 : 2, 5, "center");
  }
  c.rrect(12, 272, 104, 32, 7, 2);
  c.text("0", 36, 281, 2, 5, "center");
  c.rrect(124, 272, 48, 32, 7, 2);
  c.text(".", 148, 281, 2, 5, "center");
  c.rrect(180, 272, 48, 32, 7, 4);
  c.text("=", 204, 281, 2, 5, "center");
  return { bytes: encodeIndexedPng(width, height, CALC_PALETTE, c.pixels), width, height };
}

function drawTerminal(): { bytes: Uint8Array; width: number; height: number } {
  const width = 300;
  const height = 190;
  const c = new Canvas(width, height, 0);
  c.rect(0, 0, width, 26, 1);
  c.circle(15, 13, 4, 6);
  c.circle(30, 13, 4, 7);
  c.circle(45, 13, 4, 8);
  c.text("AURORA-NOTES", 150, 9, 1, 3, "center");
  c.text("$ PNPM TEST:UNIT", 14, 40, 1, 2);
  c.text("PASS", 14, 58, 1, 4);
  c.text("LAYOUT/PANEL.SPEC.TS", 46, 58, 1, 2);
  c.text("PASS", 14, 74, 1, 4);
  c.text("LAYOUT/SIDEBAR.SPEC.TS", 46, 74, 1, 2);
  c.text("18 PASSED (1.4S)", 14, 94, 1, 4);
  c.text("$ GIT STATUS", 14, 118, 1, 2);
  c.text("M SRC/LAYOUT/PANEL.TS", 14, 134, 1, 5);
  c.text("$", 14, 158, 1, 4);
  c.rect(24, 156, 7, 10, 4);
  return { bytes: encodeIndexedPng(width, height, TERM_PALETTE, c.pixels), width, height };
}

function drawClipCard(): { bytes: Uint8Array; width: number; height: number } {
  const width = 220;
  const height = 130;
  const c = new Canvas(width, height, 0);
  c.rrect(10, 10, 200, 110, 8, 1);
  c.rect(10, 10, 200, 22, 5);
  c.text("SIDEBAR LAYOUT", 20, 17, 1, 1);
  c.rrect(18, 40, 62, 72, 6, 2);
  c.rrect(24, 48, 50, 14, 3, 3);
  c.rrect(24, 68, 50, 10, 3, 1);
  c.rrect(24, 84, 50, 20, 4, 4);
  c.text("82%", 49, 91, 1, 1, "center");
  c.rrect(90, 40, 112, 32, 6, 2);
  c.rect(98, 48, 72, 6, 5);
  c.rect(98, 60, 52, 5, 6);
  c.rrect(90, 80, 112, 32, 6, 2);
  c.rect(98, 88, 84, 6, 3);
  c.rect(98, 100, 60, 5, 6);
  return { bytes: encodeIndexedPng(width, height, CARD_PALETTE, c.pixels), width, height };
}

type CachedPic = { bytes: Uint8Array; base64: string; width: number; height: number };
let cachedCalc: CachedPic | null = null;
let cachedTerm: CachedPic | null = null;
let cachedClip: CachedPic | null = null;

function wrapPic(pic: { bytes: Uint8Array; width: number; height: number }): CachedPic {
  return { ...pic, base64: bytesToBase64(pic.bytes) };
}

export function demoWindowPng(windowId = 101): CachedPic {
  if (windowId === 102) {
    cachedTerm ??= wrapPic(drawTerminal());
    return cachedTerm;
  }
  cachedCalc ??= wrapPic(drawCalculator());
  return cachedCalc;
}

export function demoClipPng(): CachedPic {
  cachedClip ??= wrapPic(drawClipCard());
  return cachedClip;
}
