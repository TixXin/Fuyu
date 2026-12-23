const FILE_ENDINGS = new Set([
  "txt", "json", "yaml", "yml", "toml", "ini", "cfg", "conf", "log", "csv", "tsv", "xml", "html", "htm", "css", "scss", "js", "mjs", "cjs", "ts", "tsx", "jsx", "vue", "rb", "go", "java", "kt", "swift", "lua", "sql", "cpp", "cs", "php", "bat", "cmd", "exe", "dll",
  "dmg", "pkg", "msi", "gz", "tar", "rar", "png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "heic", "tiff", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub", "wav", "ogg", "opus", "flac", "aac", "caf", "aiff", "mkv", "avi", "webm", "ttf", "otf", "woff", "db", "sqlite", "bak", "tmp",
]);
const MAX_WORD = 300;
const MAX_TEXT = 4000;
const PARTS = /^[\\/]*(?:\*\.)?(\[[0-9a-f:.]+(?:%\w+)?\]|[\p{L}\p{M}\p{N}_-]+(?:\.[\p{L}\p{M}\p{N}_-]+)*)\.?(?::(\d{1,5})(?!\d))?([:\\/?#]\S*)?$/iu;
const SCHEME = /^([a-z][a-z0-9+.-]+):([\\/]*)(?!\d+$)(\S+)$/i;
const NUMBER = /^(?:0x[0-9a-f]+|\d+)$/i;
const IPV6 = /^(?=[^:]*:)(?=.*[0-9a-f])(?:[0-9a-f.]*:)+:?[0-9a-f:.]*(?:%\w+)?$/i;
const WEB_NUMBER = /^(?:https?|wss?|ftp):\d/i;
const UNREADABLE = /%[0-9a-f]{2}|[\t\p{Cf}]/iu;
const LAST_LABEL = /^(?:[\p{L}\p{M}]{2,24}|\p{Lo}|xn--[a-z0-9-]+|i2p)$/iu;
const DATE_LETTERS = /^(?:d+|m+|y+|h+|s+)$/i;

function isAddressNumber(text) {
  const labels = text.split(".");
  if (!labels.every((label) => NUMBER.test(label))) return false;
  if (labels.length === 4) return labels.every((label) => Number(label) < 256 || /^0/.test(label));
  return labels.length === 1 && /^0x[0-9a-f]{7,8}$/i.test(text);
}

function isDomain(host, addressed) {
  const labels = host.split(".");
  const last = labels.at(-1);
  if (labels.length < 2 || !LAST_LABEL.test(last) || FILE_ENDINGS.has(last.toLowerCase())) return false;
  return addressed || !labels.every((label) => DATE_LETTERS.test(label));
}

function isIpv6(text) {
  return IPV6.test(text) && (text.includes("::") || text.split(":").length === 8);
}

function isPlainHost(text) {
  if (isIpv6(text)) return true;
  const [, host, port, rest] = PARTS.exec(text) ?? [];
  if (host === undefined || Number(port ?? 0) > 65535) return false;
  if (host.startsWith("[") || host.toLowerCase() === "localhost" || isAddressNumber(host)) return true;
  if (isDomain(host, port !== undefined || rest !== undefined)) return true;
  if (Number(port) === 22 || Number(port) >= 80) return /[^\d.]/.test(host) || host.includes(".") || host.length > 7;
  return rest !== undefined && host.includes(".") && /\p{L}/u.test(host);
}

function isHost(text) {
  if (text.length > MAX_WORD || WEB_NUMBER.test(text) || isPlainHost(text)) return true;
  const at = text.lastIndexOf("@");
  if (at > 0) {
    const rest = text.slice(at + 1);
    return (/[:/?#]/.test(rest) || text.slice(0, at).includes(":")) && (isPlainHost(rest) || isPlainHost(rest.replace(/:.*$/, "")));
  }
  const [, , slashes, rest] = SCHEME.exec(text) ?? [];
  return rest !== undefined && (slashes !== "" || isPlainHost(rest));
}

const isPort = (text) => /^\d{2,5}$/.test(text) && Number(text) <= 65535;

function plainWords(text) {
  return text
    .replace(/:\$?\{[^{}\s]*\}/g, "")
    .replace(/\$?\{[^{}\s]*\}/g, "x")
    .replace(/[\u3002\uff0e\uff61]/g, ".")
    .replace(/["'<>`]/g, "");
}

export function readsLikeHost(text) {
  return text.length > MAX_TEXT || UNREADABLE.test(text) || plainWords(text).split(/[,;|()\n\uff0c\uff1b\u3001\uff08\uff09]/).some((part) => {
    const words = part.split(/\s+/).filter((word) => word !== "");
    return words.some((word) => word.length > MAX_WORD || (word.includes("/") && isHost(word))) || (words.some(isHost) && words.every((word) => isHost(word) || isPort(word)));
  });
}
