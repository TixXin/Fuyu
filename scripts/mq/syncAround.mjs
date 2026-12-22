import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, lstatSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { LOCK_ERROR, retryOnLock, waitForIndex } from "./indexLock.mjs";
import { git, tryGit } from "./settings.mjs";
import { mergedWith } from "./upto.mjs";

export function dirtyEntries(cwd) {
  const out = execFileSync("git", ["status", "--porcelain=v1", "-z", "--untracked-files=all"], { cwd, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  const parts = out.split("\0");
  const entries = new Map();
  for (let i = 0; i < parts.length; i += 1) {
    const part = parts[i];
    if (part.length < 4) continue;
    const entry = { staged: part[0] !== " " && part[0] !== "?", untracked: part[0] === "?" };
    entries.set(part.slice(3), entry);
    if (part[0] === "R" || part[0] === "C") {
      i += 1;
      if (parts[i]) entries.set(parts[i], entry);
    }
  }
  return entries;
}

export function changedBetween(cwd, from, to) {
  return git(["diff", "--name-only", "--no-renames", "-z", from, to], cwd).split("\0").filter(Boolean);
}

function blob(cwd, rev, file) {
  if (!tryGit(["cat-file", "-e", `${rev}:${file}`], cwd).ok) return null;
  return execFileSync("git", ["cat-file", "blob", `${rev}:${file}`], { cwd, maxBuffer: 256 * 1024 * 1024 });
}

const BIG = 256 * 1024 * 1024;

function storedForm(cwd, file, content) {
  const sha = execFileSync("git", ["hash-object", "-w", "--stdin", `--path=${file}`], { cwd, input: content, encoding: "utf8" }).trim();
  return execFileSync("git", ["cat-file", "blob", sha], { cwd, maxBuffer: BIG });
}

function workTreeForm(cwd, file, content) {
  const sha = execFileSync("git", ["hash-object", "-w", "--stdin", "--no-filters"], { cwd, input: content, encoding: "utf8" }).trim();
  return execFileSync("git", ["cat-file", "--filters", `--path=${file}`, sha], { cwd, maxBuffer: BIG });
}

function mergeFile(current, base, theirs) {
  const dir = mkdtempSync(path.join(tmpdir(), "mq-sync-"));
  try {
    const files = ["current", "base", "theirs"].map((name) => path.join(dir, name));
    [current, base, theirs].forEach((content, index) => writeFileSync(files[index], content));
    const result = spawnSync("git", ["merge-file", "-p", ...files], { maxBuffer: 256 * 1024 * 1024 });
    return { text: result.stdout, clean: result.status === 0 };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function planFor(cwd, head, merged, file, entry) {
  const abs = path.join(cwd, file);
  if (entry.staged) return { file, why: "暂存区里有它的改动" };
  if (entry.untracked) return { file, why: "工作区里有一个同名的新文件" };
  const base = blob(cwd, head, file);
  const theirs = blob(cwd, merged, file);
  if (!base || !theirs || !existsSync(abs)) return { file, why: "一边新增或删除了它" };
  const current = readFileSync(abs);
  const { text, clean } = mergeFile(storedForm(cwd, file, current), base, theirs);
  return clean ? { file, abs, current, text } : { file, why: "没提交的改动和 origin/main 改了同一处" };
}

function gitWithInput(args, cwd, input = "", env = {}) {
  const result = spawnSync("git", args, { cwd, input, encoding: "utf8", env: { ...process.env, LC_ALL: "C", ...env } });
  return { ok: result.status === 0, out: `${result.stdout ?? ""}${result.stderr ?? ""}` };
}

function onDisk(cwd, file) {
  return lstatSync(path.join(cwd, file), { throwIfNoEntry: false });
}

function standsIn(cwd, file) {
  const parts = file.split("/");
  for (let depth = 1; depth < parts.length; depth += 1) {
    const parent = parts.slice(0, depth).join("/");
    const found = onDisk(cwd, parent);
    if (!found) return null;
    if (!found.isDirectory()) return parent;
  }
  return onDisk(cwd, file) ? file : null;
}

export function ignoredInTheWay(cwd, from, to) {
  const added = git(["diff", "--name-only", "--no-renames", "--diff-filter=A", "-z", from, to], cwd).split("\0").filter(Boolean);
  const spots = [...new Set(added.map((file) => standsIn(cwd, file)).filter(Boolean))];
  if (!spots.length) return [];
  const listed = git(["ls-files", "--others", "--ignored", "--exclude-standard", "-z", "--", ...spots.map((spot) => `:(literal,icase)${spot}`)], cwd);
  return listed.split("\0").filter(Boolean).map((file) => ({ file, why: "被 .gitignore 忽略的本地文件，检出会盖掉或删掉它" }));
}

function indexInfo(cwd, rev, plans) {
  return plans.map((plan) => {
    const [mode, , sha] = git(["ls-tree", rev, "--", plan.file], cwd).split(/\s+/);
    return `${mode} ${sha}\t${plan.file}\0`;
  }).join("");
}

function treeWithoutPlans(cwd, head, merged, plans) {
  if (!plans.length) return git(["rev-parse", `${merged}^{tree}`], cwd);
  const dir = mkdtempSync(path.join(tmpdir(), "mq-sync-"));
  const env = { GIT_INDEX_FILE: path.join(dir, "index") };
  try {
    const steps = [[["read-tree", merged]], [["update-index", "-z", "--index-info"], indexInfo(cwd, head, plans)], [["write-tree"]]];
    const results = steps.map(([args, input]) => gitWithInput(args, cwd, input, env));
    const failed = results.find((result) => !result.ok);
    if (failed) throw new Error(failed.out.trim());
    return results.at(-1).out.trim();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function safeCheckout(cwd, head, tree, { dryRun = false } = {}) {
  gitWithInput(["update-index", "-q", "--refresh"], cwd);
  return retryOnLock(() => gitWithInput(["read-tree", ...(dryRun ? ["-n"] : []), "-m", "-u", head, tree], cwd));
}

function refused({ out }) {
  if (LOCK_ERROR.test(out)) return { ok: false, busy: "index.lock", out };
  const files = [...out.matchAll(/'([^']+)'/g)].map((match) => match[1]);
  const why = /not uptodate/.test(out) ? "同步时刚被改了" : "没跟踪的文件挡在这里，检出会盖掉或删掉它";
  return { ok: false, blocked: files.length ? [...new Set(files)].map((file) => ({ file, why })) : [{ file: "git", why: out.trim().split("\n")[0] }] };
}

function keepEdits(cwd, merged, plans) {
  if (!plans.length) return { ok: true, raced: [] };
  const indexed = retryOnLock(() => gitWithInput(["update-index", "-z", "--index-info"], cwd, indexInfo(cwd, merged, plans)));
  if (!indexed.ok) return { ok: false, out: indexed.out };
  const raced = [];
  for (const plan of plans) {
    if (!readFileSync(plan.abs).equals(plan.current)) {
      raced.push(plan.file);
      continue;
    }
    writeFileSync(plan.abs, workTreeForm(cwd, plan.file, plan.text));
  }
  return { ok: true, raced };
}

export function syncAround(cwd, upstream) {
  const head = git(["rev-parse", "HEAD"], cwd);
  const ref = git(["symbolic-ref", "HEAD"], cwd);
  const forward = tryGit(["merge-base", "--is-ancestor", head, upstream], cwd).ok;
  const { rev: merged, conflicts } = forward ? { rev: git(["rev-parse", upstream], cwd), conflicts: [] } : mergedWith(head, upstream, cwd);
  if (!merged) return { ok: false, conflicts };
  const changed = changedBetween(cwd, head, merged);
  const touched = (dirty) => changed.filter((file) => dirty.has(file));
  const dirty = dirtyEntries(cwd);
  const plans = touched(dirty).map((file) => planFor(cwd, head, merged, file, dirty.get(file)));
  const blocked = [...plans.filter((plan) => plan.why), ...ignoredInTheWay(cwd, head, merged)];
  if (blocked.length) return { ok: false, blocked };
  if (!waitForIndex(cwd)) return { ok: false, busy: "index.lock" };
  const tree = treeWithoutPlans(cwd, head, merged, plans);
  const rehearsed = safeCheckout(cwd, head, tree, { dryRun: true });
  if (!rehearsed.ok) return refused(rehearsed);
  if (touched(dirtyEntries(cwd)).join("\0") !== plans.map((plan) => plan.file).join("\0")) return { ok: false, busy: "files" };
  if (!tryGit(["update-ref", "-m", `mq sync: ${upstream} around uncommitted files`, ref, merged, head], cwd).ok) return { ok: false, moved: true };
  const checkedOut = safeCheckout(cwd, head, tree);
  if (!checkedOut.ok) {
    tryGit(["update-ref", "-m", "mq sync: back out, checkout refused", ref, head, merged], cwd);
    return refused(checkedOut);
  }
  const kept = keepEdits(cwd, merged, plans);
  if (!kept.ok) return { ok: true, merged, kept: [], raced: plans.map((plan) => plan.file) };
  return { ok: true, merged, kept: plans.map((plan) => plan.file).filter((file) => !kept.raced.includes(file)), raced: kept.raced };
}
