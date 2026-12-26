import { spawnSync } from "node:child_process";
import { whyHalted } from "./headState.mjs";
import { INTEGRATION_BRANCH, LOCKFILES, mainCheckoutOf, tryGit } from "./settings.mjs";
import { syncAround } from "./syncAround.mjs";
import { parkJournal } from "./syncJournal.mjs";
import { resume } from "./syncResume.mjs";

const INSTALL_MS = 10 * 60_000;
const TRIES = 3;

function dependencyNames(main, rev) {
  const raw = tryGit(["show", `${rev}:package.json`], main);
  if (!raw.ok) return new Set();
  try {
    const pkg = JSON.parse(raw.out);
    return new Set([...Object.keys(pkg.dependencies ?? {}), ...Object.keys(pkg.devDependencies ?? {})]);
  } catch {
    return new Set();
  }
}

export function lockfileChanged(changedFiles) {
  return LOCKFILES.some((file) => changedFiles.includes(file));
}

export function removedDependencies(before, after) {
  return [...before].filter((name) => !after.has(name));
}

export function refreshDependencies(main, before, after) {
  const changed = tryGit(["diff", "--name-only", before, after], main).out.split("\n");
  if (!lockfileChanged(changed)) return;
  const removed = removedDependencies(dependencyNames(main, before), dependencyNames(main, after));
  if (removed.length) {
    console.error(`[sync] package.json dropped ${removed.join(", ")}; not installing in the main checkout. Run pnpm install there by hand.`);
    return;
  }
  console.log("[sync] the lockfile changed; running pnpm install in the main checkout");
  const result = spawnSync("pnpm", ["install"], { cwd: main, timeout: INSTALL_MS, shell: process.platform === "win32", stdio: "inherit" });
  if (result.status !== 0) console.error(`[sync] pnpm install failed in ${main}; run it there by hand.`);
}

function reportFailed({ failed, left = [], undid, unfinished }) {
  console.error(`[sync] stopped by an error: ${failed}`);
  if (unfinished) return;
  const stayed = `[sync] ${INTEGRATION_BRANCH} did not move`;
  if (left.length) console.error(`${stayed}, but these files could not be put back or could not be read to check: ${left.join(", ")}. Look at them with git diff before running pnpm mq:sync again.`);
  else if (undid) console.error(`${stayed}, and any files git had already written were put back. Fix the cause, then run pnpm mq:sync again.`);
  else console.error(`${stayed} and nothing was written. Fix the cause, then run pnpm mq:sync again.`);
}

function reportUndone(undone) {
  console.error(`[sync] ${INTEGRATION_BRANCH} already moved, but these uncommitted files did not get the change that came in; each still holds what its session wrote. Do not commit them yet; run pnpm mq:sync again to finish. In case it does not, both versions are kept in git:`);
  for (const { file, why, original, output } of undone) {
    console.error(`  ${file}: ${why}`);
    for (const [name, sha] of [["before", original], ["merged", output]]) console.error(`    ${name}: ${recoverWith(sha, file)}`);
  }
}

export function recoverWith(sha, file) {
  const command = `git cat-file blob ${sha} > "${file}"`;
  return process.platform === "win32" ? `${command}   (PowerShell: cmd /c '${command}')` : command;
}

function reportBlocked({ conflicts = [], blocked = [], undone = [], moved = false, busy = null, unfinished = false, halted = null, ...rest }) {
  if (halted) console.error(`[sync] ${halted}。什么都没动。`);
  if (rest.failed) reportFailed({ ...rest, unfinished });
  if (undone.length) reportUndone(undone);
  else if (unfinished) {
    console.error(`[sync] ${INTEGRATION_BRANCH} already moved, but the files it brings are not all written yet, so git status shows them as staged changes. Do not commit those; run pnpm mq:sync again to finish.`);
  }
  if (busy === "index.lock") console.error(`[sync] another git process kept index.lock the whole time; left untouched. Run pnpm mq:sync again later.`);
  else if (busy === "files") console.error(`[sync] uncommitted files changed while syncing; left untouched. Run pnpm mq:sync again.`);
  else if (busy) console.error(`[sync] ${busy} is still running; left untouched. Run pnpm mq:sync again later.`);
  if (moved) console.error(`[sync] ${INTEGRATION_BRANCH} moved while syncing (another commit); run pnpm mq:sync again.`);
  if (conflicts.length) console.error(`[sync] local ${INTEGRATION_BRANCH} and origin/${INTEGRATION_BRANCH} changed the same lines in: ${conflicts.join(", ")}. Resolve it with git merge origin/${INTEGRATION_BRANCH} only once git status shows no uncommitted tracked files; a plain git merge over other sessions' edits can wipe them (#688).`);
  if (blocked.length) {
    console.error(`[sync] uncommitted changes in the main checkout are in the way; left untouched. pnpm tasks dirty shows whose they are:`);
    for (const { file, why } of blocked) console.error(`  ${file}: ${why}`);
  }
  return unfinished || halted || rest.failed ? 1 : 0;
}

function guarded(main, work, started = false) {
  try {
    const result = work();
    if (!result.ok) parkJournal(main);
    return result;
  } catch (error) {
    return { ok: false, failed: error.message.trim().split("\n").slice(0, 3).join(" "), unfinished: parkJournal(main) || started };
  }
}

export const bringUp = (main, upstream, label = upstream) => guarded(main, () => syncAround(main, upstream, label));
export const replaceWith = (main, rev, label, expect) => guarded(main, () => syncAround(main, rev, label, { replace: true, expect }));
export const finishLeftover = (main, deps) => guarded(main, () => resume(main, deps), true);

function finishLast(main) {
  const last = finishLeftover(main);
  if (last.resumed) console.log(`[sync] finished the last sync, which had stopped while writing files.`);
  if (last.recommitted?.length) console.error(`[sync] ${last.recommitted.map(({ file, incoming, by }) => `${file} (came in with ${incoming}, committed in ${by})`).join(", ")} was committed in between and may have lost the change that came in; check git log -p -- <file>`);
  return last;
}

function bringUpNow(main, upstream) {
  let result = bringUp(main, upstream);
  for (let tries = 1; tries < TRIES && result.moved && !result.unfinished; tries += 1) result = bringUp(main, upstream);
  return result;
}

export function sync(cwd = process.cwd()) {
  let main;
  try {
    main = mainCheckoutOf(cwd);
  } catch {
    console.error("[sync] not inside a git repository; nothing to do.");
    return 0;
  }
  const halted = whyHalted(main);
  if (halted) return reportBlocked({ halted });
  const last = finishLast(main);
  if (!last.ok) return reportBlocked(last);
  const before = tryGit(["rev-parse", "--short", "HEAD"], main).out.trim();
  tryGit(["fetch", "origin", "--quiet"], main);
  const upstream = `origin/${INTEGRATION_BRANCH}`;
  if (!tryGit(["merge-base", "--is-ancestor", upstream, "HEAD"], main).ok) {
    const around = bringUpNow(main, upstream);
    if (!around.ok) return reportBlocked(around);
    if (around.kept.length) console.log(`[sync] merged around ${around.kept.length} uncommitted file(s), their edits kept on top: ${around.kept.join(", ")}`);
  }
  const after = tryGit(["rev-parse", "--short", "HEAD"], main).out.trim();
  if (before === after) {
    console.log(`[sync] ${INTEGRATION_BRANCH} already at ${after}.`);
    return 0;
  }
  console.log(`✓ ${INTEGRATION_BRANCH} ${before} → ${after}, up to origin — the dev server will pick it up.`);
  refreshDependencies(main, before, after);
  return 0;
}
