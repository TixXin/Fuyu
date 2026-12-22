const FILE_ENDINGS = new Set([
  "txt", "json", "yaml", "yml", "toml", "ini", "cfg", "conf", "log", "csv", "tsv", "xml", "html", "htm", "css", "scss", "js", "mjs", "cjs", "ts", "tsx", "jsx", "vue", "rb", "go", "java", "kt", "swift", "lua", "sql", "cpp", "cs", "php", "bat", "cmd", "exe", "dll",
  "dmg", "pkg", "msi", "gz", "tar", "rar", "png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "heic", "tiff", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub", "wav", "ogg", "opus", "flac", "aac", "caf", "aiff", "mkv", "avi", "webm", "ttf", "otf", "woff", "db", "sqlite", "bak", "tmp",
]);
const BUNDLE_ROOTS = new Set(["com", "org", "net"]);
const PARTS = /^(?:\/\/)?(?:([^\s@/]{1,256})@)?(?:\*\.)?(\[[0-9a-f:.]+(?:%\w+)?\]|[\p{L}\p{N}_-]+(?:\.[\p{L}\p{N}_-]+)*)\.?(?::(\d{1,5}))?([/?#]\S*)?$/iu;
const COPY_TARGET = /^[^\s@/:]{1,256}@([^\s@/:]+):[^\s:]+$/;
const IPV4 = /^(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)$/;
const IPV6 = /^(?=.*::)(?=.*[0-9a-f])[0-9a-f:.]+(?:%\w+)?$|^(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}(?:%\w+)?$/i;
const LAST_LABEL = /^(?:\p{L}\p{Ll}{1,23}|\p{Lu}{2,24}|\p{Lo}{1,24}|xn--[a-z0-9-]+)$/u;
const DATE_FORMAT = /^(?:([dmyhs])\1*(?:\.|$))+$/i;
const BARE_NAME = /^[\w-]*[a-z][\w-]*$/i;

function isDomain(host, addressed) {
  const labels = host.split(".");
  const last = labels.at(-1);
  if (labels.length < 2 || !LAST_LABEL.test(last) || FILE_ENDINGS.has(last.toLowerCase()) || DATE_FORMAT.test(host)) return false;
  return addressed || labels.length < 3 || !BUNDLE_ROOTS.has(labels[0]) || BUNDLE_ROOTS.has(last);
}

function isHost(text) {
  if (IPV6.test(text)) return true;
  const target = COPY_TARGET.exec(text);
  if (target && isDomain(target[1], true)) return true;
  const [, user, host, port, rest] = PARTS.exec(text) ?? [];
  if (host === undefined || Number(port ?? 0) > 65535) return false;
  if (host.startsWith("[") || host.toLowerCase() === "localhost" || IPV4.test(host)) return true;
  const addressed = port !== undefined || rest !== undefined;
  if (user !== undefined && !user.includes(":") && !addressed) return false;
  return isDomain(host, addressed) || (BARE_NAME.test(host) && (Number(port) === 22 || Number(port) >= 80));
}

const isPort = (text) => /^\d{2,5}$/.test(text) && Number(text) <= 65535;

export function readsLikeHost(text) {
  let found = false;
  for (const part of text.split(/[,;|\n，；、]/).map((piece) => piece.trim()).filter((piece) => piece !== "")) {
    const words = part.split(/\s+/);
    const hosts = words.filter(isHost).length;
    if (hosts > 0 && words.every((word) => isHost(word) || isPort(word))) found = true;
    else if (words.length > 1 || !(isPort(part) || BARE_NAME.test(part))) return false;
  }
  return found;
}
