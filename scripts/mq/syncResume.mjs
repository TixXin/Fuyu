import { rmSync } from "node:fs";
import path from "node:path";
import { clearDeadLock } from "./deadLock.mjs";
import { whyHalted } from "./headState.mjs";
import { waitForIndex } from "./indexLock.mjs";
import { tryGit } from "./settings.mjs";
import { changedBetween, checkout, dirtyEntries, halfDone, ignoredInTheWay, keepEdits, overlapping, planFor, refused, setIndex, stillHas, takeBack, treeWith } from "./syncAround.mjs";
import { NOT_A_FILE, indexEntries, onDisk, readBlob, shaIn, standsIn, startsAs, treeEntries, workBlob, workTreeForm } from "./syncFiles.mjs";
import { claimJournal, closeJournal, journalBusy, markTakenBack, readJournal } from "./syncJournal.mjs";
import { noteUndone } from "./syncUndone.mjs";

function cutOff(cwd, file, next) {
  const spot = standsIn(cwd, file);
  if (!spot) return true;
  const abs = path.join(cwd, file);
  return spot === file && next.startsWith("100") && onDisk(cwd, file).isFile() && startsAs(abs, workTreeForm(cwd, file, readBlob(cwd, shaIn(next))));
}

function survey(cwd, { head, merged, label, edits }) {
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
      if (!stillHas(cwd, was, next, now.get(file))) found.recommitted.push(file);
      found.kept.push([file, now.get(file)]);
      continue;
    }
    const abs = path.join(cwd, file);
    const work = workBlob(cwd, file);
    if (index === next) continue;
    if (index !== was) found.blocked.push({ file, why: "暂存区里有它的改动" });
    else if (work === shaIn(next) || (work === NOT_A_FILE && !next)) found.settled.push([file, next]);
    else if (work === shaIn(was)) continue;
    else if (!edits.includes(file) && next && cutOff(cwd, file, next)) found.torn.push(abs);
    else {
      plan(file);
      found.kept.push([file, was]);
    }
  }
  return found;
}

export function resume(cwd, deps) {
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
    const back = journal.takenBack ? { ok: true, left: [] } : takeBack(cwd, journal);
    if (!back.ok) return back;
    const cleared = clearDeadLock(cwd, journal, deps);
    if (!cleared.ok) {
      if (!journal.takenBack && !back.left.length) markTakenBack(cwd, journal);
      return { undid: true, left: back.left, ...cleared };
    }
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
  if (!edited.ok) return halfDone(edited);
  const undone = noteUndone(cwd, journal, recommitted);
  closeJournal(cwd);
  return { ok: true, resumed: true, recommitted: undone };
}
