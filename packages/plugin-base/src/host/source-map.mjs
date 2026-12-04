import { readFileSync, statSync } from "node:fs";
import { SourceMap } from "node:module";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { inside, outsidePlugins } from "./access.mjs";

const INLINE = "//# sourceMappingURL=data:application/json;base64,";
const POSITION = /^(.+):(\d+):(\d+)$/;

function inlineMap(file) {
  const text = readFileSync(file, "utf8");
  const at = text.lastIndexOf(INLINE);
  if (at < 0) return null;
  return new SourceMap(JSON.parse(Buffer.from(text.slice(at + INLINE.length).trim(), "base64").toString("utf8")));
}

function shown(root, file) {
  for (let base = root; ; base = dirname(base)) {
    if (base !== file && inside(base, file)) return relative(base, file).split(sep).join("/");
    if (dirname(base) === base) return file;
  }
}

function sourceFile(built, source) {
  return source.startsWith("file:") ? fileURLToPath(source) : resolve(dirname(built), source);
}

export class SourceMaps {
  constructor() {
    this.maps = new Map();
  }

  load(file) {
    let stamp;
    try {
      const stat = statSync(file);
      stamp = `${stat.mtimeMs}:${stat.size}`;
    } catch {
      return null;
    }
    const known = this.maps.get(file);
    if (known?.stamp === stamp) return known.map;
    let map = null;
    try {
      map = inlineMap(file);
    } catch {
      map = null;
    }
    this.maps.set(file, { stamp, map });
    return map;
  }

  original(root, where) {
    const found = typeof where === "string" ? POSITION.exec(where) : null;
    if (!root || !found) return where;
    const built = join(root, found[1]);
    const entry = outsidePlugins(() => this.load(built))?.findEntry(Number(found[2]) - 1, Number(found[3]) - 1);
    if (typeof entry?.originalSource !== "string") return where;
    return `${shown(root, sourceFile(built, entry.originalSource))}:${entry.originalLine + 1}:${entry.originalColumn + 1}`;
  }

  clear() {
    this.maps.clear();
  }
}
