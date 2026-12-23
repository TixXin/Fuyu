import { execFile as nodeExecFile } from "node:child_process";
import { join } from "node:path";

const CODE_PAGE_KEY = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Nls\\CodePage";
const LOOKUP_TIMEOUT_MS = 5000;
const ENCODINGS = new Map([
  [866, "ibm866"],
  [874, "windows-874"],
  [932, "shift_jis"],
  [936, "gbk"],
  [949, "euc-kr"],
  [950, "big5"],
  [1251, "windows-1251"],
  [1252, "windows-1252"],
  [1253, "windows-1253"],
  [1254, "windows-1254"],
  [1255, "windows-1255"],
  [1256, "windows-1256"],
  [1257, "windows-1257"],
  [1258, "windows-1258"],
]);

export function encodingFromRegistry(text) {
  const found = /^\s*OEMCP\s+REG_SZ\s+(\d+)\s*$/m.exec(String(text));
  return found ? ENCODINGS.get(Number(found[1])) ?? null : null;
}

export function createOutputEncoding({ platform = process.platform, env = process.env, execFile = nodeExecFile } = {}) {
  let known = null;
  return () => {
    if (platform !== "win32") return Promise.resolve(null);
    known ??= new Promise((resolve) => {
      const reg = join(env.SystemRoot ?? env.SYSTEMROOT ?? "C:\\Windows", "System32", "reg.exe");
      execFile(reg, ["query", CODE_PAGE_KEY, "/v", "OEMCP"], { windowsHide: true, shell: false, timeout: LOOKUP_TIMEOUT_MS }, (error, stdout) => {
        if (error) known = null;
        resolve(error ? null : encodingFromRegistry(stdout));
      });
    });
    return known;
  };
}

function decodeAs(encoding, bytes, fatal) {
  try {
    return new TextDecoder(encoding, { fatal, ignoreBOM: true }).decode(bytes);
  } catch {
    return null;
  }
}

function secondByteFits(lead, byte) {
  if (byte < (lead === 0xe0 ? 0xa0 : lead === 0xf0 ? 0x90 : 0x80)) return false;
  return byte <= (lead === 0xed ? 0x9f : lead === 0xf4 ? 0x8f : 0xbf);
}

export function looksLikeUtf8(bytes) {
  let whole = 0;
  let broken = 0;
  for (let at = 0; at < bytes.length; ) {
    const lead = bytes[at];
    if (lead < 0x80) {
      at += 1;
      continue;
    }
    const size = lead >= 0xc2 && lead <= 0xdf ? 2 : lead >= 0xe0 && lead <= 0xef ? 3 : lead >= 0xf0 && lead <= 0xf4 ? 4 : 0;
    let fits = 1;
    while (fits < size && at + fits < bytes.length && (fits === 1 ? secondByteFits(lead, bytes[at + 1]) : (bytes[at + fits] & 0xc0) === 0x80)) fits += 1;
    if (size > 0 && fits < size && at + fits === bytes.length) break;
    if (size > 0 && fits === size) whole += 1;
    else broken += 1;
    at += size > 0 && fits === size ? size : 1;
  }
  return whole > broken * 2;
}

export async function readOutput(bytes, outputEncoding) {
  const text = decodeAs("utf-8", bytes, true);
  if (text !== null) return text;
  if (looksLikeUtf8(bytes)) return bytes.toString("utf8");
  const encoding = await outputEncoding();
  return (encoding ? decodeAs(encoding, bytes, false) : null) ?? bytes.toString("utf8");
}
