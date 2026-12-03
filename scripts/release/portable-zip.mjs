import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { createZip } from "../../packages/plugin-manifest/src/zip.mjs";

export const PORTABLE_MARKER = "fuyu-portable.txt";
export const PORTABLE_FOLDER = "Fuyu";
export const MARKER_TEXT = [
  "浮屿便携版：数据存在 fuyu.exe 旁边的 data 文件夹里。删掉这个文件就改用平常的数据文件夹。",
  "Fuyu portable: data is kept in the data folder next to fuyu.exe. Delete this file to use the usual data folder.",
  "",
].join("\r\n");

export function portableName(version) {
  return `Fuyu_${version}_x64-portable.zip`;
}

function filesUnder(dir) {
  return readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath ?? entry.path, entry.name))
    .sort();
}

export function portableEntries({ exe, resources, tauriDir }) {
  if (!existsSync(exe)) throw new Error(`the portable zip needs ${exe}`);
  const files = [[exe, "fuyu.exe"]];
  for (const [source, dest] of Object.entries(resources)) {
    const from = join(tauriDir, source);
    if (!existsSync(from)) throw new Error(`the portable zip needs ${from}`);
    if (!statSync(from).isDirectory()) {
      files.push([from, dest]);
      continue;
    }
    for (const file of filesUnder(from)) files.push([file, `${dest}/${relative(from, file).split(sep).join("/")}`]);
  }
  return files.map(([path, name]) => ({ path, name: `${PORTABLE_FOLDER}/${name}` }));
}

export function writePortableZip({ exe, resources, tauriDir, out }) {
  const entries = portableEntries({ exe, resources, tauriDir }).map(({ path, name }) => ({ path: name, data: readFileSync(path) }));
  entries.push({ path: `${PORTABLE_FOLDER}/${PORTABLE_MARKER}`, data: Buffer.from(MARKER_TEXT, "utf8") });
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, createZip(entries));
  return out;
}
