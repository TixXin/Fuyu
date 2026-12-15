import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { issueNumbersFor, syncIssueLabels } from "../issues/labelSync.mjs";
import { readAll, tryGit } from "./taskRepo.mjs";

export const DEFAULT_LABEL_SYNC_COOLDOWN_MS = 5 * 60 * 1000;
const THIS_REPO = /github\.com[:/]tixxin\/fuyu(\.git)?$/i;

export function labelSyncCachePath(root) {
  const gitDir = tryGit(["rev-parse", "--git-dir"], root);
  if (!gitDir) return null;
  return path.resolve(root, gitDir, "fuyu-label-sync.json");
}

export function readLabelSyncCache(file) {
  if (!file || !existsSync(file)) return {};
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"));
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : {};
  } catch {
    return {};
  }
}

export function writeLabelSyncCache(file, cache, now = Date.now(), cooldownMs = DEFAULT_LABEL_SYNC_COOLDOWN_MS) {
  if (!file) return;
  const kept = {};
  for (const [key, value] of Object.entries(cache)) {
    const at = Number(value);
    if (Number.isFinite(at) && now - at < cooldownMs) kept[key] = at;
  }
  try {
    writeFileSync(file, `${JSON.stringify(kept, null, 2)}\n`);
  } catch {
    return;
  }
}

export function splitCooldownIssues(numbers, cache, now = Date.now(), cooldownMs = DEFAULT_LABEL_SYNC_COOLDOWN_MS) {
  const due = [];
  const skipped = [];
  for (const number of numbers) {
    const lastAt = Number(cache[String(number)]);
    if (Number.isFinite(lastAt) && now - lastAt >= 0 && now - lastAt < cooldownMs) skipped.push(number);
    else due.push(number);
  }
  return { due, skipped };
}

export function syncLabelsForTaskAction(
  root,
  action,
  options = {},
  {
    env = process.env,
    now = () => Date.now(),
    cooldownMs = DEFAULT_LABEL_SYNC_COOLDOWN_MS,
    cacheFile = labelSyncCachePath(root),
    originUrl = tryGit(["remote", "get-url", "origin"], root) ?? "",
    sync = (numbers, log) => syncIssueLabels([...numbers.map(String), "--quiet"], { root, log: (line) => log(`[labels] ${line}`) }),
    log = console.log,
    warn = console.warn,
  } = {},
) {
  if (options["no-labels"]) return { synced: [], skipped: [], reason: "no-labels" };
  if (env.FUYU_ISSUE_LABELS === "0") return { synced: [], skipped: [], reason: "env-disabled" };
  if (!THIS_REPO.test(originUrl)) return { synced: [], skipped: [], reason: "other-repo" };
  const ids = (options._ ?? []).filter(Boolean);
  const numbers = issueNumbersFor(readAll(root), ids);
  if (!numbers.length) return { synced: [], skipped: [], reason: "no-issues" };
  const current = now();
  const cache = readLabelSyncCache(cacheFile);
  const useCooldown = action === "add" && !options.claim;
  const { due, skipped } = useCooldown ? splitCooldownIssues(numbers, cache, current, cooldownMs) : { due: numbers, skipped: [] };
  if (skipped.length) log(`[labels] issue ${skipped.map((n) => `#${n}`).join("、")} 刚同步过，跳过重复同步`);
  if (!due.length) return { synced: [], skipped, reason: "cooldown" };
  try {
    sync(due, log);
  } catch (error) {
    const reason = `${error?.stderr || error?.message || error}`.trim().split("\n")[0];
    warn(`[labels] 没能同步 issue ${due.map((n) => `#${n}`).join("、")} 的进度标签（${reason}）；稍后 pnpm issue labels ${due.join(" ")}`);
    return { synced: [], skipped, reason: "error" };
  }
  const updated = { ...cache };
  for (const number of due) updated[String(number)] = current;
  writeLabelSyncCache(cacheFile, updated, current, cooldownMs);
  return { synced: due, skipped, reason: "synced" };
}
