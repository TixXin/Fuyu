import { execFileSync } from "node:child_process";
import { chmodSync, lstatSync, readFileSync, readdirSync, readlinkSync, renameSync, rmSync, rmdirSync, writeFileSync } from "node:fs";
import path from "node:path";

const BIG = 1 << 28;
export const NOT_A_FILE = "not a file";

export const shaIn = (entry) => entry?.split(" ")[1] ?? null;
const hashed = (cwd, args, input) => execFileSync("git", ["hash-object", ...args], { cwd, input, encoding: "utf8" }).trim();

export function treeEntries(cwd, rev) {
  const out = execFileSync("git", ["ls-tree", "-r", "-z", rev], { cwd, encoding: "utf8", maxBuffer: BIG });
  return new Map(out.split("\0").map((line) => /^(\d+) \w+ ([0-9a-f]+)\t(.+)$/s.exec(line)).filter(Boolean).map(([, mode, sha, file]) => [file, `${mode} ${sha}`]));
}

export function indexEntries(cwd) {
  const { GIT_INDEX_FILE, ...env } = process.env;
  const out = execFileSync("git", ["ls-files", "-s", "-z"], { cwd, env, encoding: "utf8", maxBuffer: BIG });
  return new Map(out.split("\0").map((line) => /^(\d+) ([0-9a-f]+) \d\t(.+)$/s.exec(line)).filter(Boolean).map(([, mode, sha, file]) => [file, `${mode} ${sha}`]));
}

export function readBlob(cwd, sha) {
  return execFileSync("git", ["cat-file", "blob", sha], { cwd, maxBuffer: BIG });
}

export function storeBlob(cwd, content) {
  return hashed(cwd, ["-w", "--stdin", "--no-filters"], content);
}

export function workTreeForm(cwd, file, content) {
  return execFileSync("git", ["cat-file", "--filters", `--path=${file}`, storeBlob(cwd, content)], { cwd, maxBuffer: BIG });
}

export function onDisk(cwd, file) {
  return lstatSync(path.join(cwd, file), { throwIfNoEntry: false });
}

export function standsIn(cwd, file) {
  const parts = file.split("/");
  for (let depth = 1; depth < parts.length; depth += 1) {
    const parent = parts.slice(0, depth).join("/");
    const found = onDisk(cwd, parent);
    if (!found) return null;
    if (!found.isDirectory()) return parent;
  }
  return onDisk(cwd, file) ? file : null;
}

export function workBlob(cwd, file) {
  const spot = standsIn(cwd, file);
  if (spot !== file) return null;
  const found = onDisk(cwd, file);
  if (found.isSymbolicLink()) return hashed(cwd, ["--stdin", "--no-filters"], readlinkSync(path.join(cwd, file)));
  return found.isFile() ? hashed(cwd, ["--", file]) : NOT_A_FILE;
}

export function startsAs(abs, full) {
  const written = readFileSync(abs);
  return written.length < full.length && full.subarray(0, written.length).equals(written);
}

function listed(cwd, file) {
  const name = path.posix.basename(file).normalize("NFC");
  return readdirSync(path.dirname(path.join(cwd, file))).some((entry) => entry.normalize("NFC") === name);
}

function leftByGit(cwd, file, was, next) {
  if (!was && standsIn(cwd, file) === file && !listed(cwd, file)) return false;
  const work = workBlob(cwd, file);
  if (work === shaIn(was) || work === NOT_A_FILE) return false;
  if (work === shaIn(next)) return true;
  if (work === null) return Boolean(was);
  return Boolean(next?.startsWith("100")) && onDisk(cwd, file).isFile() && startsAs(path.join(cwd, file), workTreeForm(cwd, file, readBlob(cwd, shaIn(next))));
}

function pruneEmpty(cwd, file) {
  for (let dir = path.posix.dirname(file); dir !== "."; dir = path.posix.dirname(dir)) {
    const found = onDisk(cwd, dir);
    if (!found?.isDirectory() || readdirSync(path.join(cwd, dir)).length) return;
    rmdirSync(path.join(cwd, dir));
  }
}

function attempt(work, otherwise) {
  try {
    return work();
  } catch {
    return otherwise;
  }
}

export function undoWritten(cwd, head, merged, files) {
  return attempt(() => putBack(cwd, head, merged, files), files);
}

function putBack(cwd, head, merged, files) {
  const [before, after] = [head, merged].map((rev) => treeEntries(cwd, rev));
  const written = (file, unreadable) => attempt(() => leftByGit(cwd, file, before.get(file), after.get(file)), unreadable);
  for (const file of files.filter((name) => !before.has(name) && written(name, false))) {
    attempt(() => {
      rmSync(path.join(cwd, file));
      pruneEmpty(cwd, file);
    });
  }
  const lost = files.filter((file) => before.has(file) && written(file, false));
  if (lost.length) attempt(() => execFileSync("git", ["checkout-index", "-f", "-u", "-z", "--stdin"], { cwd, input: lost.join("\0"), stdio: ["pipe", "ignore", "ignore"] }));
  return files.filter((file) => written(file, true));
}

export function replaceEdited(cwd, { file, abs, current, output, mode }, temp) {
  try {
    writeFileSync(temp, readBlob(cwd, output));
    chmodSync(temp, mode);
    if (standsIn(cwd, file) !== file || !readFileSync(abs).equals(current)) return "同步时又被改了，按那个会话写的留着";
    renameSync(temp, abs);
    return null;
  } catch (error) {
    return `写不进去：${error.message.split("\n")[0]}`;
  } finally {
    attempt(() => rmSync(temp, { force: true }));
  }
}
