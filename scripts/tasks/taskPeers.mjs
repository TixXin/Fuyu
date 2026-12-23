import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { isTaskId } from "./taskFile.mjs";
import { TASKS_DIR, readAll, tryGit } from "./taskRepo.mjs";
import { thisMachine } from "../mq/machine-name.mjs";

const FILE = "fuyu-peer-claims.json";
const text = (value) => (typeof value === "string" ? value.slice(0, 300) : "");

function stateFile(root) {
  return path.resolve(root, tryGit(["rev-parse", "--git-common-dir"], root) || ".git", FILE);
}

export function claimsHere(root, { host, aliases = [] } = thisMachine({ cwd: root })) {
  const untracked = new Set((tryGit(["ls-files", "--others", "--exclude-standard", "--", TASKS_DIR], root) ?? "").split("\n").map((file) => path.posix.basename(file, ".md")));
  return readAll(root).filter(({ fields }) => untracked.has(fields.id) || (fields.status === "进行中" && fields.owner && [host, ...aliases].includes(fields.host))).map(({ fields }) => ({
    id: fields.id, status: fields.status, owner: fields.owner, host: fields.host, claimed: fields.claimed, scope: fields.scope,
  }));
}

export function savePeerClaims(root, claims) {
  if (!Array.isArray(claims)) return;
  const kept = claims.filter((claim) => isTaskId(claim?.id ?? "")).map((claim) => ({
    id: claim.id,
    status: text(claim.status),
    owner: text(claim.owner),
    host: text(claim.host),
    claimed: text(claim.claimed),
    scope: Array.isArray(claim.scope) ? claim.scope.map(text).filter(Boolean) : [],
  }));
  writeFileSync(stateFile(root), `${JSON.stringify(kept, null, 2)}\n`);
}

export function peerTasks(root) {
  try {
    return JSON.parse(readFileSync(stateFile(root), "utf8")).map((fields) => ({ fields, body: "" }));
  } catch {
    return [];
  }
}
