import { execFileSync } from "node:child_process";

const TASK_FILE_RE = /^docs\/tasks\/[A-Z]\/([A-Z][0-9]+[a-z]?(?:\.[0-9]+)*)\.md$/;

function runGit(root, args, execFn = execFileSync) {
  try {
    return execFn("git", ["-C", root, ...args], {
      encoding: "utf8",
      windowsHide: true,
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return "";
  }
}

export function listRemoteClaimRefs(root, { execFn = execFileSync } = {}) {
  const refs = [];
  const hasOriginMain = Boolean(runGit(root, ["rev-parse", "--verify", "refs/remotes/origin/main"], execFn));
  if (hasOriginMain) refs.push("refs/remotes/origin/main");
  const args = hasOriginMain
    ? ["for-each-ref", "--no-merged=refs/remotes/origin/main", "--format=%(refname)", "refs/remotes/origin/land"]
    : ["for-each-ref", "--format=%(refname)", "refs/remotes/origin/land"];
  const extra = runGit(root, args, execFn);
  if (extra) {
    for (const line of extra.split(/\r?\n/)) {
      const ref = line.trim();
      if (ref && !refs.includes(ref)) refs.push(ref);
    }
  }
  return refs;
}

export function readRemoteClaims(root, { execFn = execFileSync, refs = null } = {}) {
  const targetRefs = refs ?? listRemoteClaimRefs(root, { execFn });
  const claims = new Map();
  for (const ref of targetRefs) {
    const output = runGit(root, ["grep", "-l", "^status: 进行中$", ref, "--", "docs/tasks"], execFn);
    if (!output) continue;
    for (const line of output.split(/\r?\n/)) {
      const colon = line.indexOf(":");
      const filePath = colon >= 0 ? line.slice(colon + 1).trim() : line.trim();
      const match = TASK_FILE_RE.exec(filePath);
      if (!match) continue;
      const taskId = match[1];
      if (!claims.has(taskId)) claims.set(taskId, ref);
    }
  }
  return claims;
}
