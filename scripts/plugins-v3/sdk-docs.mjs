import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, posix } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
export const PLUGIN_DOCS = "docs/plugins";
export const GITHUB = "https://github.com/TixXin/fuyu";

function githubUrl(path) {
  const kind = /\.[A-Za-z0-9]+$/.test(path) ? "blob" : "tree";
  return `${GITHUB}/${kind}/main/${path}`;
}

export function pluginDocFiles(root = ROOT) {
  return readdirSync(join(root, PLUGIN_DOCS), { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith(".md"))
    .map((entry) => entry.name)
    .sort();
}

export function docHref(target, kept = () => true) {
  if (/^(?:[a-z][a-z0-9+.-]*:|#)/i.test(target)) return target;
  const hashAt = target.indexOf("#");
  const path = hashAt < 0 ? target : target.slice(0, hashAt);
  const hash = hashAt < 0 ? "" : target.slice(hashAt);
  const resolved = path.startsWith("/") ? posix.normalize(path.slice(1)) : posix.normalize(posix.join(PLUGIN_DOCS, path));
  const inside = posix.dirname(resolved) === PLUGIN_DOCS && kept(posix.basename(resolved));
  if (inside) return path.startsWith("/") ? `${posix.basename(resolved)}${hash}` : target;
  return `${githubUrl(resolved.replace(/\/$/, ""))}${hash}`;
}

export function rewriteDocLinks(text, kept = () => true) {
  return text.replace(/\]\(([^)\s]+)\)/g, (match, target) => `](${docHref(target, kept)})`);
}

export function copyPluginDocs(targetDir, root = ROOT) {
  const files = pluginDocFiles(root);
  const kept = new Set(files);
  mkdirSync(targetDir, { recursive: true });
  for (const name of files) {
    const text = readFileSync(join(root, PLUGIN_DOCS, name), "utf8");
    writeFileSync(join(targetDir, name), rewriteDocLinks(text, (file) => kept.has(file)));
  }
  return files;
}
