import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { git, tryGit } from "./settings.mjs";

const KEEP_MS = 7 * 24 * 60 * 60_000;

const undoneFile = (cwd) => path.resolve(cwd, git(["rev-parse", "--git-path", "fuyu-sync-undone.json"], cwd));

export function undoneLately(cwd, now = Date.now()) {
  try {
    return JSON.parse(readFileSync(undoneFile(cwd), "utf8")).filter(({ at }) => now - at < KEEP_MS);
  } catch {
    return [];
  }
}

export function noteUndone(cwd, { head, merged }, files) {
  if (!files.length) return [];
  const lastIn = (range, file) => tryGit(["log", "-1", "--format=%h", range, "--", file], cwd).out;
  const found = files.map((file) => ({ file, incoming: lastIn(`${head}..${merged}`, file), by: lastIn(`${merged}..HEAD`, file), at: Date.now() }));
  writeFileSync(undoneFile(cwd), JSON.stringify([...undoneLately(cwd), ...found]));
  return found;
}
