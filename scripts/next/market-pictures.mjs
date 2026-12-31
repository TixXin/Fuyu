import { basename } from "node:path";

const MOST = 3;
const FILE_MOST = 1536 * 1024;
const SIDE_MOST = 8192;
const PIXELS_MOST = 16 * 1024 * 1024;

function png(data) {
  if (data.length < 24 || data.toString("latin1", 0, 8) !== "\x89PNG\r\n\x1a\n") return null;
  return { ending: "png", width: data.readUInt32BE(16), height: data.readUInt32BE(20) };
}

function jpeg(data) {
  if (data.length < 4 || data[0] !== 0xff || data[1] !== 0xd8) return null;
  let at = 2;
  while (at + 9 <= data.length && data[at] === 0xff) {
    const marker = data[at + 1];
    if (marker === 0xff) {
      at += 1;
      continue;
    }
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
      return { ending: "jpg", width: data.readUInt16BE(at + 7), height: data.readUInt16BE(at + 5) };
    }
    at += 2 + data.readUInt16BE(at + 2);
  }
  return null;
}

function webp(data) {
  if (data.length < 30 || data.toString("latin1", 0, 4) !== "RIFF" || data.toString("latin1", 8, 12) !== "WEBP") return null;
  const kind = data.toString("latin1", 12, 16);
  if (kind === "VP8X") return { ending: "webp", width: data.readUIntLE(24, 3) + 1, height: data.readUIntLE(27, 3) + 1 };
  if (kind === "VP8 ") return { ending: "webp", width: data.readUInt16LE(26) & 0x3fff, height: data.readUInt16LE(28) & 0x3fff };
  if (kind === "VP8L") {
    const bits = data.readUInt32LE(21);
    return { ending: "webp", width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1 };
  }
  return null;
}

export function picturesOf(files) {
  const shown = files
    .filter((file) => !basename(file.path).startsWith("."))
    .sort((left, right) => (left.path < right.path ? -1 : 1));
  if (shown.length > MOST) throw new Error(`预览图最多 ${MOST} 张，现在有 ${shown.length} 张`);
  return shown.map(({ path, data }) => {
    const read = png(data) ?? jpeg(data) ?? webp(data);
    if (!read) throw new Error(`${path} 不是能读的 PNG、JPEG 或 WebP`);
    if (data.length > FILE_MOST) throw new Error(`${path} 超过 1.5 MB`);
    const { width, height } = read;
    if (!width || !height || Math.max(width, height) > SIDE_MOST || width * height > PIXELS_MOST) {
      throw new Error(`${path} 的宽高 ${width}×${height} 不行`);
    }
    return { ...read, data };
  });
}
