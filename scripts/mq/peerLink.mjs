import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { takeLandLock } from "./landLock.mjs";
import { INTEGRATION_BRANCH, git, tryGit } from "./settings.mjs";

export const PEER_KEY = "fuyu.peer";
export const PEER_MAIN = "peer/main";
export const PEER_SENT = "peer/sent";
export const PEER_HELD = "peer/held";
const ORIGIN_MAIN = `refs/remotes/origin/${INTEGRATION_BRANCH}`;
const SSH = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4", "-o", "ControlMaster=no"];
const UNREACHABLE = /timed out|connection (refused|closed by|reset by)|could not resolve host|no route to host|network is (unreachable|down)|host is down/i;
export const unreachable = (why) => UNREACHABLE.test(why);
const NOISE = /^(warning:|\*\*|To |remote:\s*$)/i;
const PUBLIC_HOST = /(^|\.)(github\.com|gitlab\.com|bitbucket\.org|gitee\.com|gitcode\.com|codeberg\.org|sr\.ht|dev\.azure\.com|visualstudio\.com)$/i;
const SAFE_DIR = /^[\w./:-]+$/;
const TIMEOUT_MS = { ask: 45_000, move: 300_000 };
const ANSWER = "FUYU-PEER ";
const MQ = fileURLToPath(new URL("./mq.mjs", import.meta.url));

export const peerLock = (root) => path.resolve(root, git(["rev-parse", "--git-common-dir"], root), "fuyu-peer.lock");
export const takePeerLock = (root) => takeLandLock({ file: peerLock(root) });
export const rewriteRef = (sha) => `refs/fuyu/rewrite-${sha}`;
const within = (peer, limit) => Math.max(1000, Math.min(limit, (peer.until ?? Infinity) - Date.now()));

export function parsePeer(value) {
  const url = (value ?? "").trim();
  if (!url) return null;
  if (url.includes("://")) return { error: `${PEER_KEY} 写成 <ssh 主机>:<仓库目录>，不写网址（${url}）。` };
  const ssh = /^(\w[\w.@-]+):(.+)$/.exec(url);
  if (!ssh) return { url, dir: url, host: null };
  if (PUBLIC_HOST.test(ssh[1].split("@").at(-1))) return { error: `${PEER_KEY} 指向公开托管的 ${ssh[1]}，两台机器只直接互传，不经过它。` };
  if (!SAFE_DIR.test(ssh[2])) return { error: `${PEER_KEY} 里的目录 ${ssh[2]} 只能用英文字母、数字和 . _ - / :（反斜杠写成 /）。` };
  return { url, host: ssh[1], dir: ssh[2].replace(/\/+$/, "") };
}

export function configuredPeer(root) {
  const found = tryGit(["config", "--local", "--get", PEER_KEY], root);
  const peer = found.ok ? parsePeer(found.out) : null;
  if (!peer || peer.error) return peer;
  const origin = tryGit(["config", "--get", "remote.origin.url"], root).out;
  return sameAddress(root, peer.url, origin) ? { error: `${PEER_KEY} 和 origin 是同一个地址，要写另一台机器上的仓库目录。` } : peer;
}

function sameAddress(root, one, two) {
  const [a, b] = [one, two].map((url) => {
    const plain = url.trim().replace(/^file:\/\//, "").replace(/\/+$/, "").replace(/\.git$/, "");
    return /^\w[\w.@-]+:/.test(plain) ? plain.replace(/^[^@:]+@/, "") : path.resolve(root, plain);
  });
  return a === b;
}

export function firstReason(output) {
  const lines = output.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  return lines.find((line) => !NOISE.test(line)) ?? lines[0] ?? "没有说明原因";
}

function plainEnv() {
  return Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")));
}

function remoteGit(root, peer, args, limit) {
  const timeout = within(peer, limit);
  const env = { ...plainEnv(), GIT_SSH_COMMAND: ["ssh", ...SSH].join(" "), GIT_TERMINAL_PROMPT: "0" };
  const result = spawnSync("git", args, { cwd: root, env, encoding: "utf8", timeout, maxBuffer: 1 << 26, windowsHide: true });
  return { ok: result.status === 0, out: result.stdout ?? "", why: result.error?.code === "ETIMEDOUT" ? tooSlow(timeout) : firstReason(result.stderr || result.error?.message || "") };
}

const tooSlow = (timeout) => `${Math.round(timeout / 1000)} 秒没做完，这一轮先放弃`;

export function followsPeer(root) {
  const has = (ref) => tryGit(["rev-parse", "--verify", "--quiet", `refs/remotes/${ref}`], root).ok;
  return !configuredPeer(root) && has(PEER_MAIN) && !has(PEER_SENT);
}

export const ONE_EXIT = [
  "PR 只从另一台机器推：两台各推各的会抢着改同一处、互相顶掉。",
  "  提交留在本地 main 就行，那台每 10 分钟取一次，合入后这边自动跟上。",
  "  那台长时间不在线又等不了时加 --peer-offline，从本机自己的 land 分支推；那台回来后会先同步再推。",
  "  两台以后不再配对：照 docs/architecture/workflow/tasks-and-machines.md「解除配对」做，之后这台照常推。",
].join("\n");

export function askHeads(root, peer) {
  const asked = remoteGit(root, peer, ["ls-remote", peer.url, `refs/heads/${INTEGRATION_BRANCH}`, ORIGIN_MAIN, `refs/remotes/${PEER_MAIN}`], TIMEOUT_MS.ask);
  if (!asked.ok) return { ok: false, offline: unreachable(asked.why), why: asked.why };
  const heads = new Map(asked.out.split("\n").filter(Boolean).map((line) => line.split("\t").reverse()));
  const main = heads.get(`refs/heads/${INTEGRATION_BRANCH}`);
  return main ? { ok: true, main, origin: heads.get(ORIGIN_MAIN) ?? null, shared: heads.get(`refs/remotes/${PEER_MAIN}`) ?? null } : { ok: false, why: `${peer.url} 上没有 ${INTEGRATION_BRANCH}` };
}

export function fetchPeer(root, peer, { held }) {
  const refs = [`+refs/heads/${INTEGRATION_BRANCH}:refs/remotes/${PEER_MAIN}`, held && `+refs/remotes/${PEER_MAIN}:refs/remotes/${PEER_HELD}`].filter(Boolean);
  return remoteGit(root, peer, ["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", peer.url, ...refs], TIMEOUT_MS.move);
}

export function handOver(root, peer, { main, origin }) {
  const refs = [main && `${main}:refs/remotes/${PEER_MAIN}`, origin && `${origin}:${ORIGIN_MAIN}`].filter(Boolean);
  return refs.length ? remoteGit(root, peer, ["push", "--quiet", "--no-verify", peer.url, ...refs], TIMEOUT_MS.move) : { ok: true };
}

export function handRewrite(root, peer, sha) {
  return remoteGit(root, peer, ["push", "--quiet", "--no-verify", peer.url, `${sha}:${rewriteRef(sha)}`], TIMEOUT_MS.move);
}

function asciiJson(value) {
  return JSON.stringify(value).replace(/[\u0080-\uffff]/g, (char) => `\\u${char.charCodeAt(0).toString(16).padStart(4, "0")}`);
}

export function answerLine(answer) {
  return `${ANSWER}${asciiJson(answer)}`;
}

export function readAnswer(output) {
  const line = output.split(/\r?\n/).find((entry) => entry.startsWith(ANSWER));
  if (!line) return null;
  try {
    return JSON.parse(line.slice(ANSWER.length));
  } catch {
    return null;
  }
}

export function askFollow(peer, request) {
  const [command, args] = peer.host
    ? ["ssh", [...SSH, peer.host, `node ${peer.dir}/scripts/mq/mq.mjs peer-follow --repo ${peer.dir}`]]
    : [process.execPath, [MQ, "peer-follow", "--repo", path.resolve(peer.dir)]];
  const timeout = within(peer, TIMEOUT_MS.move);
  const result = spawnSync(command, args, { env: plainEnv(), input: asciiJson(request), encoding: "utf8", timeout, maxBuffer: 1 << 26, windowsHide: true });
  return readAnswer(result.stdout ?? "") ?? { ok: false, silent: true, why: result.error?.code === "ETIMEDOUT" ? tooSlow(timeout) : `${result.stderr || result.stdout || result.error?.message || "没有输出"}`.trim().split("\n").slice(-3).join(" ") };
}
