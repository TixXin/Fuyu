import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { createZip, readZip } from "../../../../../packages/plugin-manifest/src/zip.mjs";
import { checkProgram } from "../../../../../scripts/next/program-kind.mjs";

export const TARGETS = ["win-x64", "darwin-arm64"];
export const LICENSES = "LICENSES.txt";
const PROGRAM = "fuyu-page";
const MOST = 64 << 20;
const MOST_UNPACKED = 256 << 20;

const isWindows = (target) => target.startsWith("win-");
export const folderOf = (version, target) => `${PROGRAM}-v${version}-${target}`;
export const archiveOf = (version, target) => `${folderOf(version, target)}${isWindows(target) ? ".zip" : ".tar.xz"}`;
export const programIn = (target) => (isWindows(target) ? `${PROGRAM}.exe` : `bin/${PROGRAM}`);

export function versionIn(cargoToml) {
  const found = /^\[package\][^[]*?\nversion = "(\d+\.\d+\.\d+)"/m.exec(cargoToml);
  if (!found) throw new Error("no version like 1.2.3 in src/fuyu/page/Cargo.toml");
  return found[1];
}

export function protocolIn(talk) {
  const found = /const PROTOCOL: u32 = ([1-9]\d*);/.exec(talk);
  if (!found) throw new Error("no PROTOCOL in the source");
  return Number(found[1]);
}

export function pack(folder, target, out) {
  const top = basename(folder);
  if (!isWindows(target)) {
    execFileSync("tar", ["-cJf", out, "-C", dirname(folder), top], { env: { ...process.env, COPYFILE_DISABLE: "1" } });
    return;
  }
  writeFileSync(out, createZip([programIn(target), LICENSES].map((name) => ({ path: `${top}/${name}`, data: readFileSync(join(folder, name)) }))));
}

function programFrom(file, archive, member, target) {
  if (!isWindows(target)) return execFileSync("tar", ["-xJOf", file, member], { maxBuffer: MOST_UNPACKED });
  const found = readZip(archive, { maxFiles: 8, maxUnpackedBytes: MOST_UNPACKED }).find((entry) => entry.path === member);
  if (!found) throw new Error(`${file} has no ${member}`);
  return found.data;
}

const sumOf = (bytes) => createHash("sha256").update(bytes).digest("hex");

export function pinOf(file, version, target) {
  if (basename(file) !== archiveOf(version, target)) throw new Error(`${file} is not ${archiveOf(version, target)}`);
  const archive = readFileSync(file);
  if (archive.length > MOST) throw new Error(`${file} is over ${MOST} bytes, more than Fuyu takes`);
  const member = `${folderOf(version, target)}/${programIn(target)}`;
  const program = programFrom(file, archive, member, target);
  checkProgram(program, target);
  return { target, size: archive.length, sha256: sumOf(archive), programSha256: sumOf(program) };
}
