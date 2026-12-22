import { execFileSync } from "node:child_process";
import { readFileSync, rmSync } from "node:fs";
import path from "node:path";
import { whyHalted } from "./headState.mjs";
import { waitForIndex } from "./indexLock.mjs";
import { tryGit } from "./settings.mjs";
import { changedBetween, checkout, dirtyEntries, halfDone, ignoredInTheWay, keepEdits, overlapping, planFor, refused, setIndex, treeWith } from "./syncAround.mjs";
import { NOT_A_FILE, onDisk, readBlob, shaIn, standsIn, startsAs, treeEntries, undoWritten, workBlob, workTreeForm } from "./syncFiles.mjs";
import { claimJournal, closeJournal, contentHash, journalBusy, readJournal } from "./syncJournal.mjs";

function indexEntries(cwd) {
  const out = execFileSync("git", ["ls-files", "-s", "-z"], { cwd, encoding: "utf8", maxBuffer: 1 << 28 });
  return new Map(out.split("\0").map((line) => /^(\d+) ([0-9a-f]+) \d\t(.+)$/s.exec(line)).filter(Boolean).map(([, mode, sha, file]) => [file, `${mode} ${sha}`]));
}

function cutOff(cwd, file, next) {
  const spot = standsIn(cwd, file);
  if (!spot) return true;
  const abs = path.join(cwd, file);
  return spot === file && next.startsWith("100") && onDisk(cwd, file).isFile() && startsAs(abs, workTreeForm(cwd, file, readBlob(cwd, shaIn(next))));
}

function survey(cwd, { head, merged, label, edits, pending = [] }) {
  const [before, after, now] = [head, merged, "HEAD"].map((rev) => treeEntries(cwd, rev));
  const staged = indexEntries(cwd);
  const found = { plans: [], settled: [], kept: [], recommitted: [], torn: [], blocked: [] };
  const plan = (file) => {
    const planned = planFor(cwd, head, merged, file, {}, label);
    if (planned.why) found.blocked.push(planned);
    else found.plans.push(planned);
  };
  const changed = changedBetween(cwd, head, merged);
  const others = new Map([...dirtyEntries(cwd)].filter(([file]) => !changed.includes(file)));
  found.blocked.push(...overlapping(cwd, head, merged, others));
  for (const file of changed) {
    const [was, next, index] = [before.get(file), after.get(file), staged.get(file)];
    if (now.get(file) !== next) {
      found.recommitted.push(file);
      found.kept.push([file, now.get(file)]);
      continue;
    }
    const abs = path.join(cwd, file);
    const work = workBlob(cwd, file);
    const edit = edits[file];
    if (index === next) {
      if (!edit || !work || work === NOT_A_FILE) continue;
      if (pending.includes(file) || contentHash(readFileSync(abs)) === edit.current) plan(file);
    } else if (index !== was) found.blocked.push({ file, why: "暂存区里有它的改动" });
    else if (work === shaIn(next) || (work === NOT_A_FILE && !next)) found.settled.push([file, next]);
    else if (work === shaIn(was)) continue;
    else if (!edit && next && cutOff(cwd, file, next)) found.torn.push(abs);
    else {
      plan(file);
      found.kept.push([file, was]);
    }
  }
  return found;
}

function clearHalfWritten(cwd, { head, merged, edits }) {
  const [before, now] = [head, "HEAD"].map((rev) => treeEntries(cwd, rev));
  const dirty = dirtyEntries(cwd);
  undoWritten(cwd, head, merged, changedBetween(cwd, head, merged).filter((file) => !edits[file] && before.get(file) === now.get(file) && !dirty.get(file)?.staged));
}

export function resume(cwd) {
  const journal = readJournal(cwd);
  if (!journal) return { ok: true };
  const halted = whyHalted(cwd);
  if (halted) return { ok: false, halted };
  if (journal.torn) {
    closeJournal(cwd);
    return { ok: true };
  }
  if (journalBusy(journal)) return { ok: false, busy: `另一轮同步，pid ${journal.pid}` };
  const mainMoved = () => tryGit(["merge-base", "--is-ancestor", journal.merged, "HEAD"], cwd).ok;
  if (!waitForIndex(cwd)) return { ok: false, unfinished: mainMoved(), busy: "index.lock" };
  if (!mainMoved()) {
    clearHalfWritten(cwd, journal);
    closeJournal(cwd);
    return { ok: true };
  }
  claimJournal(cwd, journal);
  const { plans, settled, kept, recommitted, torn, blocked } = survey(cwd, journal);
  if (blocked.length) return { ok: false, unfinished: true, blocked };
  const indexed = setIndex(cwd, settled);
  if (!indexed.ok) return { ...refused(indexed), unfinished: true };
  const ignored = ignoredInTheWay(cwd, journal.head, journal.merged);
  if (ignored.length) return { ok: false, unfinished: true, blocked: ignored };
  for (const file of torn) rmSync(file, { force: true });
  tryGit(["update-index", "-q", "--refresh"], cwd);
  const checkedOut = checkout(cwd, journal.head, treeWith(cwd, journal.merged, kept));
  if (!checkedOut.ok) return { ...refused(checkedOut), unfinished: true };
  const edited = keepEdits(cwd, journal.merged, plans);
  if (!edited.ok) return { ...halfDone(edited), recommitted };
  closeJournal(cwd);
  return { ok: true, resumed: true, recommitted };
}
