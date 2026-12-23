import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { LOCK_ERROR, retryOnLock, waitForIndex, whyMainStays } from "./indexLock.mjs";
import { whyHalted } from "./headState.mjs";
import { INTEGRATION_BRANCH, git, tryGit } from "./settings.mjs";
import { indexEntries, onDisk, readBlob, replaceEdited, shaIn, standsIn, storeBlob, treeEntries, undoWritten, workBlob, workTreeForm } from "./syncFiles.mjs";
import { closeJournal, openJournal, parkJournal } from "./syncJournal.mjs";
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

const BIG = 256 * 1024 * 1024;

function storedForm(cwd, file, content) {
  const sha = execFileSync("git", ["hash-object", "-w", "--stdin", `--path=${file}`], { cwd, input: content, encoding: "utf8" }).trim();
  return execFileSync("git", ["cat-file", "blob", sha], { cwd, maxBuffer: BIG });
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

function entryAt(cwd, rev, file) {
  const [mode, , sha] = git(["ls-tree", rev, "--", file], cwd).split(/\s+/);
  return sha ? `${mode} ${sha}` : null;
}

export function stillHas(cwd, was, next, now) {
  if (!was) return Boolean(now);
  if (![was, next, now].every((entry) => entry?.startsWith("100"))) return false;
  const [base, theirs, ours] = [was, next, now].map((entry) => readBlob(cwd, shaIn(entry)));
  const { text, clean } = mergeFile(ours, base, theirs);
  return clean && text.equals(ours);
}

export function planFor(cwd, head, merged, file, entry, label) {
  const abs = path.join(cwd, file);
  if (entry.staged) return { file, why: "暂存区里有它的改动" };
  if (entry.untracked) return { file, why: "工作区里有一个同名的新文件" };
  const [base, theirs] = [head, merged].map((rev) => entryAt(cwd, rev, file));
  const spot = standsIn(cwd, file);
  if (!base || !theirs || !spot) return { file, why: "一边新增或删除了它" };
  const found = onDisk(cwd, spot);
  if (spot !== file || !found.isFile() || ![base, theirs].every((side) => side.startsWith("100"))) return { file, why: "一边把它换成了目录或符号链接" };
  const current = readFileSync(abs);
  const { text, clean } = mergeFile(storedForm(cwd, file, current), readBlob(cwd, shaIn(base)), readBlob(cwd, shaIn(theirs)));
  return clean ? { file, abs, current, original: storeBlob(cwd, current), output: storeBlob(cwd, workTreeForm(cwd, file, text)), mode: modeAfter(found.mode, base, theirs) } : { file, why: `没提交的改动和 ${label} 改了同一处` };
}

function modeAfter(mode, base, theirs) {
  const [was, next] = [base, theirs].map((side) => side.startsWith("100755"));
  if (was === next || Boolean(mode & 0o100) !== was) return mode & 0o777;
  return (next ? mode | 0o111 : mode & ~0o111) & 0o777;
}

export function overlapping(cwd, from, to, dirty) {
  const folds = tryGit(["config", "--type=bool", "--get", "core.ignorecase"], cwd).out === "true";
  const key = (file) => (folds ? file.normalize("NFC").toLowerCase() : file).replace(/\/$/, "");
  const parents = (file) => file.split("/").slice(0, -1).map((_, depth, parts) => parts.slice(0, depth + 1).join("/"));
  const added = addedBetween(cwd, from, to);
  const at = new Map(added.map((file) => [key(file), file]));
  const under = new Map(added.flatMap((file) => parents(key(file)).map((dir) => [dir, file])));
  return [...dirty.keys()].flatMap((file) => {
    const mine = key(file);
    const same = at.get(mine);
    const theirs = (same !== file && same) || under.get(mine) || parents(mine).map((dir) => at.get(dir)).find(Boolean);
    return theirs ? [{ file, why: `没提交，和新来的 ${theirs} 占同一个位置` }] : [];
  });
}

function addedBetween(cwd, from, to) {
  return git(["diff", "--name-only", "--no-renames", "--diff-filter=A", "-z", from, to], cwd).split("\0").filter(Boolean);
}

function gitWithInput(args, cwd, input = "", env = {}) {
  const result = spawnSync("git", args, { cwd, input, encoding: "utf8", env: { ...process.env, LC_ALL: "C", ...env } });
  return { ok: result.status === 0, out: `${result.stdout ?? ""}${result.stderr ?? ""}` };
}

export function ignoredInTheWay(cwd, from, to) {
  const spots = [...new Set(addedBetween(cwd, from, to).map((file) => standsIn(cwd, file)).filter(Boolean))];
  if (!spots.length) return [];
  const listed = git(["ls-files", "--others", "--ignored", "--exclude-standard", "-z", "--", ...spots.map((spot) => `:(literal,icase)${spot}`)], cwd);
  return listed.split("\0").filter(Boolean).map((file) => ({ file, why: "被 .gitignore 忽略的本地文件，检出会盖掉或删掉它" }));
}

function indexInfo(entries) {
  return entries.map(([file, entry]) => `${entry ?? `0 ${"0".repeat(40)}`}\t${file}\0`).join("");
}

export function setIndex(cwd, entries) {
  if (!entries.length) return { ok: true, out: "" };
  return retryOnLock(() => gitWithInput(["update-index", "-z", "--index-info"], cwd, indexInfo(entries)));
}

export function treeWith(cwd, rev, entries) {
  if (!entries.length) return git(["rev-parse", `${rev}^{tree}`], cwd);
  const dir = mkdtempSync(path.join(tmpdir(), "mq-sync-"));
  const env = { GIT_INDEX_FILE: path.join(dir, "index") };
  try {
    const steps = [[["read-tree", rev]], [["update-index", "-z", "--index-info"], indexInfo(entries)], [["write-tree"]]];
    const results = steps.map(([args, input]) => gitWithInput(args, cwd, input, env));
    const failed = results.find((result) => !result.ok);
    if (failed) throw new Error(failed.out.trim());
    return results.at(-1).out.trim();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export function checkout(cwd, head, tree, { dryRun = false } = {}) {
  return retryOnLock(() => gitWithInput(["read-tree", ...(dryRun ? ["-n"] : []), "-m", "-u", head, tree], cwd));
}

const REFUSALS = [
  [/^error: Entry '(.+)' not uptodate/, "和索引记录的不一样（刚被改过，或标了 assume-unchanged / skip-worktree）"],
  [/^error: Entry '(.+)' (?:would be overwritten|overlaps with)/, "暂存区里有它的改动"],
  [/^error: (?:Untracked working tree file|Updating) '(.+)' would /, "没跟踪的文件挡在这里，检出会盖掉或删掉它"],
];

export function refused({ out }) {
  if (LOCK_ERROR.test(out)) return { ok: false, busy: "index.lock" };
  const lines = out.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  const found = lines.flatMap((line) => REFUSALS.flatMap(([pattern, why]) => (pattern.test(line) ? [[pattern.exec(line)[1], why]] : [])));
  if (found.length) return { ok: false, blocked: [...new Map(found)].map(([file, why]) => ({ file, why })) };
  const errors = lines.filter((line) => /^(error|fatal): /.test(line));
  const shown = errors.length ? errors : lines;
  return { ok: false, failed: [...new Set([shown[0], shown.at(-1)])].filter(Boolean).join(" ") || "git 没说原因" };
}

export function keepEdits(cwd, merged, plans) {
  const temp = path.resolve(cwd, git(["rev-parse", "--git-path", "fuyu-sync-file"], cwd));
  const undone = [];
  for (const plan of plans) {
    const why = replaceEdited(cwd, plan, temp);
    if (why) undone.push({ file: plan.file, why, original: plan.original, output: plan.output });
  }
  const replaced = plans.filter((plan) => !undone.some((entry) => entry.file === plan.file));
  const indexed = setIndex(cwd, replaced.map((plan) => [plan.file, entryAt(cwd, merged, plan.file)]));
  if (!undone.length && indexed.ok) return { ok: true };
  parkJournal(cwd);
  return { ok: false, undone, out: indexed.out };
}

const REFUSED_MERGE = /would be overwritten by merge|untracked working tree files would be|not possible because you have unmerged/;

export function takeBack(cwd, { head, merged, edits = [] }) {
  const [before, after, now] = [head, merged, "HEAD"].map((rev) => treeEntries(cwd, rev));
  const staged = indexEntries(cwd);
  const incoming = changedBetween(cwd, head, merged).filter((file) => !edits.includes(file) && before.get(file) === now.get(file));
  const written = incoming.filter((file) => staged.get(file) === after.get(file));
  const outdated = changedBetween(cwd, head, "HEAD").filter((file) => staged.get(file) === before.get(file) && workBlob(cwd, file) === shaIn(now.get(file)));
  const reset = setIndex(cwd, [...written, ...outdated].map((file) => [file, now.get(file)]));
  if (!reset.ok) return refused(reset);
  const ours = incoming.filter((file) => written.includes(file) || staged.get(file) === before.get(file));
  return { ok: true, left: undoWritten(cwd, head, merged, ours) };
}

function fastForward(cwd, { head, merged, label }) {
  const forwarded = retryOnLock(() => gitWithInput(["merge", "--ff-only", "--no-autostash", "--quiet", merged], cwd, "", { GIT_REFLOG_ACTION: `mq sync: ${label}` }));
  if (forwarded.ok) return { ok: true, merged, kept: [] };
  if (LOCK_ERROR.test(forwarded.out)) return refused(forwarded);
  const back = takeBack(cwd, { head, merged });
  if (!back.ok) return { ...back, leftover: true };
  const stays = whyMainStays(cwd, head);
  if (stays) return { undid: true, left: back.left, ...stays };
  const rehearsed = REFUSED_MERGE.test(forwarded.out) ? checkout(cwd, head, merged, { dryRun: true }) : forwarded;
  if (rehearsed.ok) return { ok: false, busy: "files" };
  const stopped = refused(rehearsed);
  return stopped.failed ? { ...stopped, undid: true, left: back.left } : stopped;
}

function backOut(cwd, result, head, merged, files) {
  const stopped = refused(result);
  return stopped.failed ? { ...stopped, undid: true, left: undoWritten(cwd, head, merged, files) } : stopped;
}

export function halfDone({ out, undone = [] }) {
  return undone.length ? { ok: false, unfinished: true, undone } : { ...refused({ out }), unfinished: true };
}

export function syncAround(cwd, upstream, label = upstream, { replace = false, expect = null } = {}) {
  const halted = whyHalted(cwd);
  if (halted) return { ok: false, halted };
  const head = git(["rev-parse", "HEAD"], cwd);
  if (expect && head !== expect) return { ok: false, moved: true };
  const ref = `refs/heads/${INTEGRATION_BRANCH}`;
  const forward = replace || tryGit(["merge-base", "--is-ancestor", head, upstream], cwd).ok;
  const { rev: merged, conflicts } = forward ? { rev: git(["rev-parse", upstream], cwd), conflicts: [] } : mergedWith(head, upstream, cwd);
  if (!merged) return { ok: false, conflicts };
  const changed = changedBetween(cwd, head, merged);
  const inTheWay = (dirty) => overlapping(cwd, head, merged, dirty);
  const touched = (dirty) => changed.filter((file) => dirty.has(file));
  const dirty = dirtyEntries(cwd);
  const plans = touched(dirty).map((file) => planFor(cwd, head, merged, file, dirty.get(file), label));
  const blocked = [...plans.filter((plan) => plan.why), ...inTheWay(dirty), ...ignoredInTheWay(cwd, head, merged)];
  if (blocked.length) return { ok: false, blocked };
  if (!waitForIndex(cwd)) return { ok: false, busy: "index.lock" };
  const stays = whyMainStays(cwd, head);
  if (stays) return stays;
  const tree = treeWith(cwd, merged, plans.map((plan) => [plan.file, entryAt(cwd, head, plan.file)]));
  gitWithInput(["update-index", "-q", "--refresh"], cwd);
  const rehearsed = checkout(cwd, head, tree, { dryRun: true });
  if (!rehearsed.ok) return refused(rehearsed);
  const now = dirtyEntries(cwd);
  if (inTheWay(now).length || touched(now).join("\0") !== plans.map((plan) => plan.file).join("\0")) return { ok: false, busy: "files" };
  const changedState = whyHalted(cwd);
  if (changedState) return { ok: false, halted: changedState };
  const forwards = !plans.length && !replace;
  const edits = plans.map((plan) => plan.file);
  if (!openJournal(cwd, { head, merged, label, edits })) return { ok: false, busy: "另一轮同步" };
  if (forwards) {
    const forwarded = fastForward(cwd, { head, merged, label });
    if (!forwarded.leftover) closeJournal(cwd);
    return forwarded;
  }
  const moved = tryGit([...(replace ? ["-c", "core.hooksPath=/dev/null"] : []), "update-ref", "-m", `mq sync: ${label} around uncommitted files`, ref, merged, head], cwd);
  if (!moved.ok) {
    closeJournal(cwd);
    return whyMainStays(cwd, head, moved.out.trim().split("\n").at(-1) || "git 没说原因");
  }
  const checkedOut = checkout(cwd, head, tree);
  if (!checkedOut.ok) {
    const stopped = backOut(cwd, checkedOut, head, merged, changed.filter((file) => !dirty.has(file)));
    const backedOut = tryGit(["-c", "core.hooksPath=/dev/null", "update-ref", "-m", "mq sync: back out, checkout refused", ref, head, merged], cwd).ok;
    if (backedOut) closeJournal(cwd);
    return { ...stopped, unfinished: !backedOut };
  }
  const edited = keepEdits(cwd, merged, plans);
  if (!edited.ok) return halfDone(edited);
  closeJournal(cwd);
  return { ok: true, merged, kept: plans.map((plan) => plan.file) };
}
