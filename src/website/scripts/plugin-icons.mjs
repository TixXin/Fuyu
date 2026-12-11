import { createHash } from "node:crypto";
import { mkdir, readdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

export const ICON_DIR = "plugin-icons";
const EXTENSIONS = new Set([".svg", ".png", ".webp", ".jpg", ".jpeg"]);
const MAX_ICON_BYTES = 512 * 1024;

function extensionOf(url) {
  const match = /\.[a-z0-9]+$/i.exec(new URL(url).pathname);
  const ext = match ? match[0].toLowerCase() : "";
  return EXTENSIONS.has(ext) ? ext : null;
}

export function iconFileName(plugin, ext) {
  return `${plugin.id.replace("/", "-")}${ext}`;
}

async function download(fetchImpl, source) {
  const response = await fetchImpl(source.url, { signal: AbortSignal.timeout(20_000) });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (bytes.length === 0 || bytes.length > MAX_ICON_BYTES) throw new Error("icon size out of range");
  const actual = createHash("sha256").update(bytes).digest("hex");
  if (source.sha256 && actual !== source.sha256) throw new Error("icon sha256 differs from the index");
  return bytes;
}

export async function localizeIcons(plugins, { publicDir, fetchImpl = fetch, log = () => {} }) {
  const dir = join(publicDir, ICON_DIR);
  await mkdir(dir, { recursive: true });
  const existing = new Set(await readdir(dir));
  const keep = new Set();
  const result = [];
  for (const { iconSource, ...plugin } of plugins) {
    let icon = null;
    const ext = iconSource ? extensionOf(iconSource.url) : null;
    if (iconSource && ext) {
      const file = iconFileName(plugin, ext);
      try {
        await writeFile(join(dir, file), await download(fetchImpl, iconSource));
        icon = `${ICON_DIR}/${file}`;
      } catch (error) {
        if (existing.has(file)) icon = `${ICON_DIR}/${file}`;
        log(`icon ${plugin.name}: ${error.message}${icon ? ", keeping the committed copy" : ""}`);
      }
      if (icon) keep.add(file);
    }
    result.push({ ...plugin, icon });
  }
  for (const file of existing) {
    if (!keep.has(file)) await rm(join(dir, file), { force: true });
  }
  return result;
}
