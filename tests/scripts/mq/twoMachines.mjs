import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { peerSync } from "../../../scripts/mq/peer.mjs";

for (const key of Object.keys(process.env)) if (key.startsWith("GIT_")) delete process.env[key];

export const git = (args, cwd) => execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
export const head = (dir) => git(["rev-parse", "HEAD"], dir);
export const status = (dir) => git(["status", "--porcelain"], dir);
export const lines = (change = {}) => Array.from({ length: 12 }, (_, i) => change[i] ?? `line ${i}`).join("\n") + "\n";
export const raw = (dir, file) => readFileSync(path.join(dir, file), "utf8");
export const text = (dir, file) => raw(dir, file).replace(/\r\n/g, "\n");
export const write = (dir, file, content) => {
  mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
  writeFileSync(path.join(dir, file), content);
};
export const commit = (dir, file, content, message = `edit ${file}`) => {
  write(dir, file, content);
  git(["add", file], dir);
  git(["commit", "-q", "-m", message, "--", file], dir);
  return head(dir);
};

export async function twoMachines(work) {
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-peer-")));
  const [origin, mac, win, dispatch] = ["origin.git", "mac", "win", "dispatch"].map((name) => path.join(root, name));
  try {
    git(["init", "-q", "--bare", "-b", "main", origin], root);
    for (const dir of [mac, win]) {
      git(["clone", "-q", "-c", "core.autocrlf=false", "-c", `core.hooksPath=${path.join(dir, ".git", "hooks")}`, "-c", "user.email=t@t", "-c", `user.name=${path.basename(dir)}`, origin, dir], root);
      if (dir === mac) {
        git(["checkout", "-q", "-B", "main"], mac);
        commit(mac, "f.txt", lines(), "base");
        git(["push", "-q", "origin", "main"], mac);
      }
    }
    git(["config", "fuyu.peer", win], mac);
    const said = [];
    const woken = [];
    const lander = { asleep: false };
    const reach = (message) => {
      if (lander.asleep) return { ok: false, why: "asleep" };
      woken.push(message);
      return { ok: true, via: "test" };
    };
    const wakeWith = { byId: reach, byName: reach, bark: () => false, login: () => false };
    const sync = (deps = {}) => {
      said.length = 0;
      return peerSync({ cwd: mac, env: { FUYU_DISPATCH_DIR: dispatch }, log: (line) => said.push(line), wakeWith, notifyUser: () => {}, ...deps });
    };
    await work({ origin, mac, win, dispatch, sync, said, woken, lander, wakeWith });
  } finally {
    rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
  }
}

export const ids = (dir, range = "HEAD") => git(["rev-list", range], dir).split("\n");
