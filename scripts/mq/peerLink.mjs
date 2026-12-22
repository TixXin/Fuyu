import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";

export const PEER_KEY = "fuyu.peer";
export const PEER_MAIN = "peer/main";
export const PEER_SENT = "peer/sent";
const ORIGIN_MAIN = `refs/remotes/origin/${INTEGRATION_BRANCH}`;
const SSH = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4", "-o", "ControlMaster=no"];
const SAFE_DIR = /^[\w./:-]+$/;
const TIMEOUT_MS = { ask: 45_000, move: 300_000 };
const ANSWER = "FUYU-PEER ";
const MQ = fileURLToPath(new URL("./mq.mjs", import.meta.url));

export function parsePeer(value) {
  const url = (value ?? "").trim();
  if (!url) return null;
  const ssh = /^(\w[\w.@-]+):(.+)$/.exec(url);
  if (!ssh) return { url, dir: url, host: null };
  if (!SAFE_DIR.test(ssh[2])) return { error: `${PEER_KEY} 里的目录 ${ssh[2]} 只能用英文字母、数字和 . _ - / :（反斜杠写成 /）。` };
  return { url, host: ssh[1], dir: ssh[2].replace(/\/+$/, "") };
}

export function configuredPeer(root) {
  const found = tryGit(["config", "--local", "--get", PEER_KEY], root);
  return found.ok ? parsePeer(found.out) : null;
}

function plainEnv() {
  return Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")));
}

function remoteGit(root, args, timeout) {
  const env = { ...plainEnv(), GIT_SSH_COMMAND: ["ssh", ...SSH].join(" "), GIT_TERMINAL_PROMPT: "0" };
  const result = spawnSync("git", args, { cwd: root, env, encoding: "utf8", timeout, maxBuffer: 1 << 26, windowsHide: true });
  return { ok: result.status === 0, out: result.stdout ?? "", why: `${result.stderr || result.error?.message || ""}`.trim() };
}

export function askHeads(root, peer) {
  const asked = remoteGit(root, ["ls-remote", peer.url, `refs/heads/${INTEGRATION_BRANCH}`, ORIGIN_MAIN], TIMEOUT_MS.ask);
  if (!asked.ok) return { ok: false, why: asked.why };
  const heads = new Map(asked.out.split("\n").filter(Boolean).map((line) => line.split("\t").reverse()));
  const main = heads.get(`refs/heads/${INTEGRATION_BRANCH}`);
  return main ? { ok: true, main, origin: heads.get(ORIGIN_MAIN) ?? null } : { ok: false, why: `${peer.url} 上没有 ${INTEGRATION_BRANCH}` };
}

export function fetchPeer(root, peer) {
  return remoteGit(root, ["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", peer.url, `+refs/heads/${INTEGRATION_BRANCH}:refs/remotes/${PEER_MAIN}`], TIMEOUT_MS.move);
}

export function handOver(root, peer, { main, origin }) {
  const refs = [main && `${main}:refs/remotes/${PEER_MAIN}`, origin && `${origin}:${ORIGIN_MAIN}`].filter(Boolean);
  return refs.length ? remoteGit(root, ["push", "--quiet", "--no-verify", peer.url, ...refs], TIMEOUT_MS.move) : { ok: true };
}

export function answerLine(answer) {
  return `${ANSWER}${JSON.stringify(answer).replace(/[\u0080-\uffff]/g, (char) => `\\u${char.charCodeAt(0).toString(16).padStart(4, "0")}`)}`;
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
  const result = spawnSync(command, args, { env: plainEnv(), input: JSON.stringify(request), encoding: "utf8", timeout: TIMEOUT_MS.move, maxBuffer: 1 << 26, windowsHide: true });
  return readAnswer(result.stdout ?? "") ?? { ok: false, silent: true, why: `${result.stderr || result.stdout || result.error?.message || "没有输出"}`.trim().split("\n").slice(-3).join(" ") };
}
