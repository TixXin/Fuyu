import { readFileSync } from "node:fs";
import path from "node:path";
import { claimsHere, savePeerClaims } from "../tasks/taskPeers.mjs";
import { dispatchDir } from "./autolandAlert.mjs";
import { claimClashes, tell } from "./peerClaims.mjs";
import { PEER_HELD, PEER_MAIN, PEER_SENT, answerLine, askHeads, configuredPeer, fetchPeer, handOver, peerLock, takePeerLock } from "./peerLink.mjs";
import { whyHalted } from "./headState.mjs";
import { applyRewrite, pendingRewrite } from "./peerRewrite.mjs";
import { AWAY_FILE, CLASH_FILE, clearTrouble, conflictReport, noteTrouble, undoneTrouble, whyStuck } from "./peerReport.mjs";
import { INTEGRATION_BRANCH, git, mainCheckoutOf, tryGit } from "./settings.mjs";
import { bringUp, finishLeftover, lockfileChanged, refreshDependencies } from "./sync.mjs";
import { changedBetween } from "./syncAround.mjs";
import { undoneLately } from "./syncUndone.mjs";
import { mergedWith } from "./upto.mjs";

const ROUNDS = 3;
const BLOCKED_GRACE_MS = 2 * 60 * 60_000;
const FAILED_GRACE_MS = 30 * 60_000;
const AWAY_GRACE_MS = 24 * 60 * 60_000;
const ROUND_MS = 2 * 60_000;
const BY_HAND_MS = 10 * 60_000;

const shaOf = (root, rev) => {
  const found = tryGit(["rev-parse", "--verify", "--quiet", `${rev}^{commit}`], root);
  return found.ok ? found.out : null;
};
const contains = (root, rev, part) => tryGit(["merge-base", "--is-ancestor", part, rev], root).ok;
const broke = ({ halted, failed }) => Boolean(halted || failed);
const stuckState = (broken) => (broken ? "failed" : "blocked");

function join(root, ours, theirs) {
  const other = shaOf(root, theirs);
  if (!other) return { rev: ours };
  return contains(root, other, ours) ? { rev: other } : mergedWith(ours, theirs, root);
}

function joined(root) {
  return [PEER_SENT, PEER_HELD, PEER_MAIN].reduce((sofar, theirs) => (sofar.rev ? join(root, sofar.rev, theirs) : sofar), { rev: shaOf(root, "HEAD") });
}

function newerOrigin(root, theirs) {
  const mine = shaOf(root, `origin/${INTEGRATION_BRANCH}`);
  if (!mine || mine === theirs) return null;
  return !theirs || contains(root, mine, theirs) ? mine : null;
}

function finishLast(root, say) {
  const last = finishLeftover(root);
  if (last.resumed) say("上一轮写文件写到一半停了，已经补完");
  return last;
}

function tellSame(root, peer, head) {
  const theirs = tell(root, peer, { target: head });
  if (theirs.ok) return { state: "same", theirs };
  if (theirs.moved) return { state: "again" };
  return { state: stuckState(theirs.silent || broke(theirs)), unfinished: theirs.unfinished, why: `对方${whyStuck(theirs)}` };
}

function step(root, peer, say) {
  const last = finishLast(root, say);
  if (!last.ok) return { state: stuckState(broke(last)), unfinished: last.unfinished, why: `本机${whyStuck(last)}` };
  const heads = askHeads(root, peer);
  if (!heads.ok) return { state: heads.offline ? "offline" : "failed", why: heads.offline ? heads.why : `问不到对方：${heads.why}` };
  const head = shaOf(root, "HEAD");
  const origin = newerOrigin(root, heads.origin);
  if (heads.main === head && heads.shared === head && !origin) {
    const { theirs, ...result } = tellSame(root, peer, head);
    sayTheirRepair(theirs, say);
    return result;
  }
  const held = heads.shared && heads.shared !== shaOf(root, PEER_SENT);
  if (held || heads.main !== shaOf(root, PEER_MAIN)) {
    const fetched = fetchPeer(root, peer, { held });
    if (!fetched.ok) return { state: "failed", why: `取不到对方的提交：${fetched.why}` };
  }
  const { rev, conflicts = [] } = joined(root);
  if (!rev) return conflicts.length ? { state: "conflict", files: conflicts } : { state: "failed", why: "仓库内部合并没做成" };
  git(["update-ref", "-m", "mq peer: handing over", `refs/remotes/${PEER_SENT}`, rev], root);
  const handed = handOver(root, peer, { main: rev === heads.shared ? null : rev, origin });
  if (!handed.ok) return { state: "failed", why: `传不过去：${handed.why}` };
  const stuck = [];
  let unfinished = false;
  let broken = false;
  let again = false;
  if (rev !== head) {
    const local = bringUp(root, rev, PEER_MAIN);
    if (local.ok) {
      say(`本机 ${head.slice(0, 9)} → ${git(["rev-parse", "--short=9", "HEAD"], root)}`);
      if (local.kept.length) say(`绕开了没提交的文件，改动还在：${local.kept.join("、")}`);
      refreshDependencies(root, head, shaOf(root, "HEAD"));
    } else if (local.moved || local.conflicts?.length) again = true;
    else stuck.push(`本机${whyStuck(local)}`);
    unfinished ||= Boolean(local.unfinished);
    broken ||= broke(local);
  }
  const theirs = tell(root, peer, { target: rev });
  sayTheirRepair(theirs, say);
  if (rev !== heads.main) {
    if (theirs.ok) {
      say(`对方 ${heads.main.slice(0, 9)} → ${rev.slice(0, 9)}`);
      if (theirs.kept?.length) say(`对方绕开了没提交的文件：${theirs.kept.join("、")}`);
      if (theirs.lockfile) say("对方的依赖变了，在那台的桌面终端里跑一次 pnpm install（ssh 会话里装不了）");
    } else if (theirs.moved) again = true;
    else if (theirs.silent) return { state: "failed", why: `对方没跟上：${theirs.why}。那边的脚本太旧时，在那台跑一次 git merge --ff-only ${PEER_MAIN}` };
    else stuck.push(`对方${whyStuck(theirs)}`);
    unfinished ||= Boolean(theirs.unfinished);
    broken ||= broke(theirs);
  }
  if (stuck.length) return { state: stuckState(broken), unfinished, why: stuck.join("；") };
  return { state: again || shaOf(root, "HEAD") !== rev ? "again" : "synced", rev };
}

function sayTheirRepair(theirs, say) {
  if (theirs?.repaired) say("对方上一轮写文件写到一半停了，已经补完");
}

function away(state, why, root) {
  const [what, how] = state === "offline"
    ? ["连不上对方", "看那台有没有开机、有没有联网"]
    : ["一直有一轮同步占着锁", `确认没有 mq:peer 在跑，再删 ${peerLock(root)}`];
  return { name: AWAY_FILE, key: state, summary: `两台机器超过一天没同步：${what}`, message: `${why}\n${how}。`, graceMs: AWAY_GRACE_MS, remindMs: Infinity };
}

function reportClashes(root, dir, say, deps) {
  const clashes = claimClashes(root);
  if (!clashes.length) return clearTrouble(dir, CLASH_FILE);
  say(`两台认领了同一个任务：${clashes.join("；")}`);
  noteTrouble(dir, { name: CLASH_FILE, key: clashes.join(" "), summary: `两台认领了同一个任务：${clashes.length} 个`, message: `${clashes.join("\n")}\n让两边的会话商量由谁做，另一个跑 pnpm tasks release；都提交了会变成冲突，两台停止同步。` }, deps);
}

function reportUndone(root, peer, dir, say, deps) {
  for (const [where, entries] of [["本机", undoneLately(root)], ["对方", peer.undone]]) {
    if (!entries) continue;
    const trouble = undoneTrouble(where, entries);
    if (!entries.length) clearTrouble(dir, trouble.name);
    else if (noteTrouble(dir, trouble, deps)) say(trouble.message);
  }
}

function report(root, dir, result, say, deps) {
  if (result.state === "offline" || result.state === "busy") {
    say(result.state === "offline" ? `连不上对方，这一轮跳过：${result.why}` : result.why);
    noteTrouble(dir, away(result.state, result.why, root), deps);
    return;
  }
  clearTrouble(dir, AWAY_FILE);
  reportClashes(root, dir, say, deps);
  if (result.state === "same" || result.state === "synced") {
    clearTrouble(dir);
    if (result.state === "synced") say(`两边都在 ${result.rev.slice(0, 9)}`);
    return;
  }
  if (result.state === "again") return say(`两边一直有新提交，试了 ${ROUNDS} 次，下一轮再来`);
  const trouble = result.state === "conflict"
    ? { key: `conflict ${result.files.join(" ")}`, summary: `两台机器的提交冲突：${result.files.slice(0, 5).join("、")}`, message: conflictReport(root, result.files) }
    : { key: result.state, summary: result.state === "blocked" ? "两台机器超过 2 小时没同步上" : "两台机器的同步一直失败", message: result.why, graceMs: result.state === "blocked" ? BLOCKED_GRACE_MS : FAILED_GRACE_MS };
  say(result.state === "blocked" ? `${trouble.message}；已经传过去的不受影响，下一轮再跟` : trouble.message);
  noteTrouble(dir, trouble, deps);
}

function checkoutOf(cwd) {
  try {
    return mainCheckoutOf(cwd);
  } catch {
    return null;
  }
}

export function peerSync({ cwd = process.cwd(), env = process.env, log = console.log, budgetMs = ROUND_MS, ...deps } = {}) {
  const root = checkoutOf(cwd);
  const peer = root && configuredPeer(root);
  if (!peer) return { state: "off" };
  const say = (line) => log(`[peer] ${line}`);
  const timed = { ...peer, until: Date.now() + budgetMs };
  const result = caught(() => attempt(root, timed, say));
  if (!timed.swapped && !result.halted && ["conflict", "failed", "blocked"].includes(result.state) && !peer.error) caught(() => tell(root, timed));
  const dir = dispatchDir(env);
  const noting = { ...deps, env };
  for (const reported of [caught(() => reportUndone(root, timed, dir, say, noting)), caught(() => report(root, dir, result, say, noting))]) {
    if (reported?.state === "failed") say(reported.why);
  }
  return result;
}

function caught(work) {
  try {
    return work();
  } catch (error) {
    return { state: "failed", why: `这一轮没跑完：${error.message.split("\n")[0]}` };
  }
}

function attempt(root, peer, say) {
  if (peer.error) return { state: "failed", why: peer.error };
  const halted = whyHalted(root);
  if (halted) return { state: "failed", halted: true, why: `本机的${halted}` };
  if (pendingRewrite(root)) return { state: "blocked", why: "改写两台共有的提交做到一半，先跑 pnpm mq:peer-rewrite --continue" };
  const lock = takePeerLock(root);
  if (!lock.ok) return { state: "busy", why: `已经有一轮在跑（pid ${lock.holder?.pid ?? "?"}）` };
  try {
    let result = step(root, peer, say);
    for (let round = 1; round < ROUNDS && result.state === "again" && Date.now() < peer.until; round += 1) result = step(root, peer, say);
    return result;
  } finally {
    lock.release();
  }
}

export function peerCommand() {
  const { state, unfinished } = peerSync({ budgetMs: BY_HAND_MS });
  if (state === "off") console.log("[peer] 没有配对方的地址（git config fuyu.peer），什么都不做");
  if (state === "same") console.log("[peer] 两边一样");
  return unfinished || ["conflict", "failed"].includes(state) ? 1 : 0;
}

export function follow(root, { target, claims, rewrite }) {
  savePeerClaims(root, claims);
  const done = target || rewrite ? catchUp(root, target, rewrite) : { ok: true };
  return { ...done, claims: claimsHere(root), undone: undoneLately(root) };
}

function catchUp(root, target, rewrite) {
  const halted = whyHalted(root);
  if (halted) return { ok: false, halted };
  if (!rewrite && (!/^[0-9a-f]{40,64}$/.test(target) || !shaOf(root, target))) return { ok: false, why: `没有收到提交 ${target}` };
  const lock = takePeerLock(root);
  if (!lock.ok) return { ok: false, busy: "上一轮还没跑完" };
  try {
    if (rewrite) return applyRewrite(root, rewrite);
    const last = finishLeftover(root);
    if (!last.ok) return last;
    const repair = { repaired: Boolean(last.resumed) };
    const head = shaOf(root, "HEAD");
    if (contains(root, head, target)) return { ok: true, kept: [], lockfile: false, ...repair };
    if (!contains(root, target, head)) return { ok: false, moved: true };
    const done = bringUp(root, target, PEER_MAIN);
    return done.ok ? { ok: true, kept: done.kept, lockfile: lockfileChanged(changedBetween(root, head, target)), ...repair } : { ...done, ...repair };
  } finally {
    lock.release();
  }
}

export function followCommand(repo) {
  let answer;
  try {
    answer = follow(path.resolve(repo || process.cwd()), JSON.parse(readFileSync(0, "utf8")));
  } catch (error) {
    answer = { ok: false, why: error.message };
  }
  console.log(answerLine(answer));
  return 0;
}
