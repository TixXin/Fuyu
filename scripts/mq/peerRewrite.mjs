import { readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { PEER_HELD, PEER_MAIN, PEER_SENT, askFollow, askHeads, configuredPeer, handRewrite, rewriteRef, takePeerLock } from "./peerLink.mjs";
import { INTEGRATION_BRANCH, git, mainCheckoutOf, tryGit } from "./settings.mjs";
import { finishLeftover, replaceWith } from "./sync.mjs";

const FILE = "fuyu-peer-rewrite.json";
const SHA = /^[0-9a-f]{40,64}$/;
const ORIGIN = `refs/remotes/origin/${INTEGRATION_BRANCH}`;
const HOW = "用法：pnpm mq:peer-rewrite <改好的提交> --yes | --continue | --abort";

const stateFile = (root) => path.resolve(root, git(["rev-parse", "--git-common-dir"], root), FILE);
const shaOf = (root, rev) => tryGit(["rev-parse", "--verify", "--quiet", `${rev}^{commit}`], root).out || null;
const contains = (root, rev, part) => tryGit(["merge-base", "--is-ancestor", part, rev], root).ok;
const short = (sha) => sha.slice(0, 9);

export function pendingRewrite(root) {
  try {
    return JSON.parse(readFileSync(stateFile(root), "utf8"));
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

export function applyRewrite(root, { from, to, origin }) {
  if (![to, origin].every((sha) => SHA.test(sha ?? "") && shaOf(root, sha))) return { ok: false, why: "没有收到改好的提交" };
  const last = finishLeftover(root);
  if (!last.ok) return last;
  const head = shaOf(root, "HEAD");
  if (!contains(root, head, to)) {
    if (head !== from && !contains(root, to, head)) return { ok: false, extra: tryGit(["log", "--oneline", "-20", head, "--not", to, ...(shaOf(root, from) ? [from] : [])], root).out.split("\n").filter(Boolean) };
    const moved = replaceWith(root, to, "改好的提交");
    if (!moved.ok) return moved;
  }
  const refs = [PEER_MAIN, PEER_SENT, PEER_HELD].filter((ref) => ref === PEER_MAIN || shaOf(root, `refs/remotes/${ref}`)).map((ref) => `refs/remotes/${ref}`);
  for (const ref of refs) git(["update-ref", "-m", "mq peer-rewrite", ref, to], root);
  if (!contains(root, origin, shaOf(root, ORIGIN) ?? origin)) git(["update-ref", "-m", "mq peer-rewrite", ORIGIN, origin], root);
  tryGit(["update-ref", "-d", rewriteRef(to)], root);
  return { ok: true };
}

function whyNot({ blocked = [], extra, busy, moved, failed, why }) {
  if (blocked.length) return `没提交的改动挡着：${blocked.map((entry) => `${entry.file}（${entry.why}）`).join("、")}`;
  if (extra) return `这期间有新提交，旧历史上接了：\n${extra.map((line) => `    ${line}`).join("\n")}`;
  if (busy) return `git 正被别的进程占着（${busy}）`;
  return moved ? "刚有新提交" : failed || why || "原因不明";
}

function stop(say, step, result, more = "") {
  say(`停在第 ${step} 步：${whyNot(result)}`);
  say(`处理完跑 pnpm mq:peer-rewrite --continue 接着做${more}。做完之前两台不同步。`);
  return 1;
}

function drive(root, peer, state, say) {
  const lock = takePeerLock(root);
  if (!lock.ok) return stop(say, 0, { busy: `mq:peer，pid ${lock.holder?.pid ?? "?"}` });
  try {
    return steps(root, peer, state, say);
  } finally {
    lock.release();
  }
}

function steps(root, peer, state, say) {
  const request = { from: state.from, to: state.to, origin: state.origin };
  say(`1/3 把 ${short(state.to)} 传给对方（放在单独的引用里，不强推）`);
  const handed = handRewrite(root, peer, state.to);
  if (!handed.ok) return stop(say, 1, handed, "；两台都还没变，也可以 --abort");
  say("2/3 对方换过去");
  const theirs = askFollow(peer, { rewrite: request });
  if (!theirs.ok) return stop(say, 2, theirs, "；对方没换过去时也可以 --abort");
  say("3/3 本机换过去");
  const mine = applyRewrite(root, request);
  if (!mine.ok) return stop(say, 3, mine, mine.extra ? `；本机多出来的提交先在独立克隆里 git rebase --onto ${short(state.to)} ${short(state.from)}，再用结果重新跑 pnpm mq:peer-rewrite <结果> --yes` : "");
  rmSync(stateFile(root), { force: true });
  say(`两台都换到了 ${short(state.to)}，恢复同步。从旧历史分出去的克隆不要直接搬回，先 git rebase --onto 新的提交。`);
  return 0;
}

function begin(root, peer, rev, yes, say) {
  const [from, to, origin] = ["HEAD", rev, ORIGIN].map((name) => shaOf(root, name));
  const refuse = (line) => (say(line), 1);
  if (!to) return refuse(`找不到提交 ${rev}`);
  if (contains(root, to, from)) return refuse(`${short(to)} 本来就接在 ${INTEGRATION_BRANCH} 后面，不用改写，跑 pnpm mq:peer 就行。`);
  if (origin && !contains(root, to, origin)) return refuse(`${short(to)} 不包含 origin/${INTEGRATION_BRANCH}，换过去以后下次同步会把旧提交合回来。GitHub 上也要改写的，先改好那边再 git fetch origin。`);
  const heads = askHeads(root, peer);
  if (!heads.ok) return refuse(`问不到对方：${heads.why}`);
  if (heads.main !== from && !(shaOf(root, heads.main) && contains(root, to, heads.main))) return refuse(`两台还不一样（对方在 ${short(heads.main)}），先跑 pnpm mq:peer 同步好。`);
  say(`两台的 ${INTEGRATION_BRANCH} 从 ${short(from)} 换成 ${short(to)}，去掉这些提交：`);
  say(tryGit(["log", "--oneline", from, "--not", to], root).out);
  say(`文件变化：${tryGit(["diff", "--shortstat", from, to], root).out.trim() || "没有"}`);
  if (!yes) return refuse("看清楚了再加 --yes。两台上的会话先停下提交。");
  const state = { from, to, origin: origin ?? to };
  writeFileSync(stateFile(root), JSON.stringify(state));
  return drive(root, peer, state, say);
}

export function peerRewrite(args, { cwd = process.cwd(), log = console.log } = {}) {
  const root = mainCheckoutOf(cwd);
  const say = (line) => log(`[peer-rewrite] ${line}`);
  const peer = configuredPeer(root);
  if (!peer || peer.error) return say(peer?.error ?? "只在发起同步的那台（配了 fuyu.peer）上跑"), 1;
  if (tryGit(["rev-parse", "--abbrev-ref", "HEAD"], root).out !== INTEGRATION_BRANCH) return say(`主工作区不在 ${INTEGRATION_BRANCH} 上`), 1;
  const pending = pendingRewrite(root);
  if (args.includes("--abort")) {
    const heads = pending && askHeads(root, peer);
    if (pending && (contains(root, "HEAD", pending.to) || !heads.ok || heads.main === pending.to)) return say("已经有一台换过去了，或问不到对方，不能放弃；跑 --continue"), 1;
    rmSync(stateFile(root), { force: true });
    return say(pending ? "放弃了，两台都没变，恢复同步" : "没有做到一半的改写"), 0;
  }
  if (args.includes("--continue")) return pending ? drive(root, peer, pending, say) : (say("没有做到一半的改写"), 1);
  const rev = args.find((arg) => !arg.startsWith("-"));
  return rev ? begin(root, peer, rev, args.includes("--yes"), say) : (say(HOW), 1);
}
