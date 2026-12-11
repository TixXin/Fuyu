import { gunzipSync, inflateRawSync } from "node:zlib";

const MAX_UNPACKED = 1024 * 1024 * 1024;
const ZIP_END = 0x06054b50;
const ZIP_CENTRAL = 0x02014b50;
const ZIP_LOCAL = 0x04034b50;

function archiveError(message) {
  return Object.assign(new Error(message), { code: "archive" });
}

const clean = (name) => name.replace(/\\/g, "/").replace(/^(?:\.\/)+/, "");

function zipEnd(buf) {
  for (let at = buf.length - 22; at >= Math.max(0, buf.length - 22 - 0xffff); at -= 1) {
    if (buf.readUInt32LE(at) === ZIP_END) return at;
  }
  throw archiveError("not a zip file");
}

export function zipEntry(buf, wanted) {
  const end = zipEnd(buf);
  const count = buf.readUInt16LE(end + 10);
  let at = buf.readUInt32LE(end + 16);
  if (count === 0xffff || at === 0xffffffff) throw archiveError("zip64 archives are not supported");
  for (let index = 0; index < count; index += 1) {
    if (at + 46 > buf.length || buf.readUInt32LE(at) !== ZIP_CENTRAL) throw archiveError("broken zip directory");
    const flags = buf.readUInt16LE(at + 8);
    const method = buf.readUInt16LE(at + 10);
    const compressed = buf.readUInt32LE(at + 20);
    const size = buf.readUInt32LE(at + 24);
    const nameLength = buf.readUInt16LE(at + 28);
    const skip = nameLength + buf.readUInt16LE(at + 30) + buf.readUInt16LE(at + 32);
    const local = buf.readUInt32LE(at + 42);
    const name = clean(buf.toString("utf8", at + 46, at + 46 + nameLength));
    at += 46 + skip;
    if (name !== wanted) continue;
    if (flags & 0x1) throw archiveError(`${wanted} is encrypted`);
    if (local + 30 > buf.length || buf.readUInt32LE(local) !== ZIP_LOCAL) throw archiveError("broken zip entry");
    const start = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
    const data = buf.subarray(start, start + compressed);
    if (method === 0) return Buffer.from(data);
    if (method === 8) return inflateRawSync(data, { maxOutputLength: Math.max(size, 1) });
    throw archiveError(`${wanted} uses zip compression method ${method}`);
  }
  return null;
}

const octal = (buf, at, length) => parseInt(buf.toString("latin1", at, at + length).replace(/\0.*$/, "").trim() || "0", 8);

function paxPath(body) {
  for (const line of body.toString("utf8").split("\n")) {
    const match = /^\d+ path=(.*)$/.exec(line);
    if (match) return match[1];
  }
  return null;
}

export function tarEntry(buf, wanted) {
  let at = 0;
  let longName = null;
  while (at + 512 <= buf.length) {
    const header = buf.subarray(at, at + 512);
    if (header.every((byte) => byte === 0)) return null;
    const size = octal(header, 124, 12);
    const type = String.fromCharCode(header[156] || 48);
    const body = buf.subarray(at + 512, at + 512 + size);
    at += 512 + Math.ceil(size / 512) * 512;
    if (type === "L") {
      longName = body.toString("utf8").replace(/\0.*$/s, "");
      continue;
    }
    if (type === "x") {
      longName = paxPath(body) ?? longName;
      continue;
    }
    const prefix = header.toString("utf8", 345, 500).replace(/\0.*$/s, "");
    const short = header.toString("utf8", 0, 100).replace(/\0.*$/s, "");
    const name = clean(longName ?? (prefix ? `${prefix}/${short}` : short));
    longName = null;
    if (name === wanted && (type === "0" || type === "7")) return Buffer.from(body);
  }
  return null;
}

export function extractEntry(kind, archive, wanted) {
  if (kind === "zip") return zipEntry(archive, wanted);
  if (kind === "tar.gz") return tarEntry(gunzipSync(archive, { maxOutputLength: MAX_UNPACKED }), wanted);
  throw archiveError(`unknown archive kind ${kind}`);
}
