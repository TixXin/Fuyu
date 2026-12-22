import { readFileSync } from "node:fs";
import path from "node:path";
import { claimsHere, savePeerClaims } from "../tasks/taskPeers.mjs";
import { dispatchDir } from "./autolandAlert.mjs";
import { takeLandLock } from "./landLock.mjs";
import { PEER_MAIN, PEER_SENT, answerLine, askFollow, askHeads, configuredPeer, fetchPeer, handOver } from "./peerLink.mjs";
import { clearTrouble, conflictReport, noteTrouble } from "./peerReport.mjs";
import { INTEGRATION_BRANCH, git, mainCheckoutOf, tryGit } from "./settings.mjs";
import { bringUp, lockfileChanged, refreshDependencies } from "./sync.mjs";
import { changedBetween } from "./syncAround.mjs";
import { mergedWith } from "./upto.mjs";

const ROUNDS = 3;
const BLOCKED_GRACE_MS = 2 * 60 * 60_000;
const FAILED_GRACE_MS = 30 * 60_000;

const shaOf = (root, rev) => {
  const found = tryGit(["rev-parse", "--verify", "--quiet", `${rev}^{commit}`], root);
  return found.ok ? found.out : null;
};
const contains = (root, rev, part) => tryGit(["merge-base", "--is-ancestor", part, rev], root).ok;
const onMain = (root) => tryGit(["rev-parse", "--abbrev-ref", "HEAD"], root).out.trim() === INTEGRATION_BRANCH;
const takePeerLock = (root) => takeLandLock({ file: path.resolve(root, git(["rev-parse", "--git-common-dir"], root), "fuyu-peer.lock") });

function join(root, ours, theirs) {
  const other = shaOf(root, theirs);
  if (!other) return { rev: ours };
  return contains(root, other, ours) ? { rev: other } : mergedWith(ours, theirs, root);
}

function joined(root) {
  const withSent = join(root, shaOf(root, "HEAD"), PEER_SENT);
  return withSent.rev ? join(root, withSent.rev, PEER_MAIN) : withSent;
}

function whyStuck({ blocked = [], busy, moved, branch, why }) {
  if (blocked.length) return `没提交的改动挡着：${blocked.map((entry) => `${entry.file}（${entry.why}）`).join("、")}`;
  if (busy) return `git 正被别的进程占着（${busy}）`;
  if (moved) return `${INTEGRATION_BRANCH} 刚有新提交`;
  if (branch) return `不在 ${INTEGRATION_BRANCH} 上（${branch}）`;
  return why || "原因不明";
}

function newerOrigin(root, theirs) {
  const mine = shaOf(root, `origin/${INTEGRATION_BRANCH}`);
  if (!mine || mine === theirs) return null;
  return !theirs || contains(root, mine, theirs) ? mine : null;
}

function tell(root, peer, target) {
  const answer = askFollow(peer, { target, claims: claimsHere(root) });
  if (answer.claims) savePeerClaims(root, answer.claims);
  return answer;
}

function step(root, peer, say) {
  const heads = askHeads(root, peer);
  if (!heads.ok) return { state: "offline", why: heads.why };
  const head = shaOf(root, "HEAD");
  const origin = newerOrigin(root, heads.origin);
  if (heads.main === head && heads.shared === head && !origin) {
    tell(root, peer, head);
    return { state: "same" };
  }
  if (heads.main !== shaOf(root, PEER_MAIN)) {
    const fetched = fetchPeer(root, peer);
    if (!fetched.ok) return { state: "failed", why: `取不到对方的提交：${fetched.why}` };
  }
  const { rev, conflicts = [] } = joined(root);
  if (!rev) return conflicts.length ? { state: "conflict", files: conflicts } : { state: "failed", why: "仓库内部合并没做成" };
  const handed = handOver(root, peer, { main: rev === heads.shared ? null : rev, origin });
  if (!handed.ok) return { state: "failed", why: `传不过去：${handed.why}` };
  git(["update-ref", "-m", "mq peer: handed over", `refs/remotes/${PEER_SENT}`, rev], root);
  const stuck = [];
  let again = false;
  if (rev !== head) {
    const local = bringUp(root, rev, PEER_MAIN);
    if (local.ok) {
      say(`本机 ${head.slice(0, 9)} → ${git(["rev-parse", "--short=9", "HEAD"], root)}`);
      if (local.kept.length) say(`绕开了没提交的文件，改动还在：${local.kept.join("、")}`);
      if (local.raced.length) say(`${local.raced.join("、")} 在同步时被改了，按那个会话写的留着，git diff 里会看到对方的改动像被撤掉，要补回去`);
      refreshDependencies(root, head, shaOf(root, "HEAD"));
    } else if (local.moved || local.conflicts?.length) again = true;
    else stuck.push(`本机${whyStuck(local)}`);
  }
  const theirs = tell(root, peer, rev);
  if (rev !== heads.main) {
    if (theirs.ok) {
      say(`对方 ${heads.main.slice(0, 9)} → ${rev.slice(0, 9)}`);
      if (theirs.kept?.length) say(`对方绕开了没提交的文件：${theirs.kept.join("、")}`);
      if (theirs.raced?.length) say(`对方的 ${theirs.raced.join("、")} 在同步时被改了，按那边会话写的留着，要补上这次的改动`);
      if (theirs.lockfile) say("对方的依赖变了，在那台的桌面终端里跑一次 pnpm install（ssh 会话里装不了）");
    } else if (theirs.moved) again = true;
    else if (theirs.silent) return { state: "failed", why: `对方没跟上：${theirs.why}。那边的脚本太旧时，在那台跑一次 git merge --ff-only ${PEER_MAIN}` };
    else stuck.push(`对方${whyStuck(theirs)}`);
  }
  if (stuck.length) return { state: "blocked", why: stuck.join("；") };
  return { state: again || shaOf(root, "HEAD") !== rev ? "again" : "synced", rev };
}

function report(root, dir, result, say, deps) {
  if (result.state === "same" || result.state === "synced") {
    clearTrouble(dir);
    if (result.state === "synced") say(`两边都在 ${result.rev.slice(0, 9)}`);
    return;
  }
  if (result.state === "offline") return say(`连不上对方，这一轮跳过：${result.why.split("\n").at(-1)}`);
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

export function peerSync({ cwd = process.cwd(), env = process.env, log = console.log, ...deps } = {}) {
  const root = checkoutOf(cwd);
  const peer = root && configuredPeer(root);
  if (!peer) return { state: "off" };
  const say = (line) => log(`[peer] ${line}`);
  if (peer.error) {
    say(peer.error);
    return { state: "failed", why: peer.error };
  }
  if (!onMain(root)) {
    say(`主工作区不在 ${INTEGRATION_BRANCH} 上，不同步`);
    return { state: "failed", why: "branch" };
  }
  const lock = takePeerLock(root);
  if (!lock.ok) {
    say(`已经有一轮在跑（pid ${lock.holder?.pid ?? "?"}）`);
    return { state: "busy" };
  }
  try {
    let result = step(root, peer, say);
    for (let round = 1; round < ROUNDS && result.state === "again"; round += 1) result = step(root, peer, say);
    report(root, dispatchDir(env), result, say, deps);
    return result;
  } catch (error) {
    say(`这一轮没跑完：${error.message.split("\n")[0]}`);
    return { state: "failed", why: error.message };
  } finally {
    lock.release();
  }
}

export function peerCommand() {
  const { state } = peerSync();
  if (state === "off") console.log("[peer] 没有配对方的地址（git config fuyu.peer），什么都不做");
  if (state === "same") console.log("[peer] 两边一样");
  return ["conflict", "failed"].includes(state) ? 1 : 0;
}

export function follow(root, { target, claims }) {
  savePeerClaims(root, claims);
  return { ...catchUp(root, target), claims: claimsHere(root) };
}

function catchUp(root, target) {
  if (!onMain(root)) return { ok: false, branch: tryGit(["rev-parse", "--abbrev-ref", "HEAD"], root).out.trim() };
  if (!/^[0-9a-f]{40,64}$/.test(target ?? "") || !shaOf(root, target)) return { ok: false, why: `没有收到提交 ${target}` };
  const lock = takePeerLock(root);
  if (!lock.ok) return { ok: false, busy: "上一轮还没跑完" };
  try {
    const head = shaOf(root, "HEAD");
    if (contains(root, head, target)) return { ok: true, kept: [], raced: [], lockfile: false };
    if (!contains(root, target, head)) return { ok: false, moved: true };
    const done = bringUp(root, target, PEER_MAIN);
    return done.ok ? { ok: true, kept: done.kept, raced: done.raced, lockfile: lockfileChanged(changedBetween(root, head, target)) } : done;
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
