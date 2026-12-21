import { spawnSync } from "node:child_process";
import {
  parseShowcaseMarker,
  renderWelcomeComment,
  SHOWCASE_LABEL,
  SHOWCASE_TITLE,
} from "./contributorsIssueMentions.mjs";

export const BODY_WRITE_ATTEMPTS = 3;

export function runGh(args, { spawn = spawnSync, input } = {}) {
  const res = spawn("gh", args, {
    encoding: "utf8",
    input,
    maxBuffer: 25 * 1024 * 1024,
  });
  if (res.error) throw res.error;
  return {
    ok: res.status === 0,
    status: res.status ?? 1,
    stdout: res.stdout || "",
    stderr: res.stderr || "",
  };
}

function ghJson(method, endpoint, payload, spawn) {
  return runGh(["api", "-X", method, endpoint, "--input", "-"], { spawn, input: JSON.stringify(payload) });
}

export function findShowcaseIssue({ repo, label = SHOWCASE_LABEL, spawn = spawnSync, warn = console.warn } = {}) {
  const res = runGh([
    "api",
    `repos/${repo}/issues?labels=${encodeURIComponent(label)}&state=open&per_page=10`,
  ], { spawn });
  if (!res.ok) {
    warn(`[contributors:issue] warning: could not query existing showcase issue (${res.stderr.trim() || res.status})`);
    return null;
  }
  let list;
  try {
    list = JSON.parse(res.stdout || "[]");
  } catch {
    return null;
  }
  if (!Array.isArray(list)) return null;
  const labelled = list.filter((item) => item && !item.pull_request);
  const match = labelled.find((item) => item.title === SHOWCASE_TITLE && parseShowcaseMarker(item.body || "").found);
  for (const item of labelled) {
    if (item !== match) warn(`[contributors:issue] warning: ignoring #${item.number}: labelled ${label} but missing the showcase title or marker`);
  }
  if (!match) return null;
  return { number: match.number, nodeId: match.node_id, title: match.title, body: match.body || "", url: match.html_url || "" };
}

function ensureLabelExists({ repo, label = SHOWCASE_LABEL, spawn }) {
  const check = runGh(["api", `repos/${repo}/labels/${encodeURIComponent(label)}`], { spawn });
  if (check.ok) return;
  ghJson("POST", `repos/${repo}/labels`, {
    name: label,
    color: "0ea5e9",
    description: "Pinned contributors showcase issue (auto-updated)",
  }, spawn);
}

function createShowcaseIssue({ repo, body, spawn, log }) {
  ensureLabelExists({ repo, spawn });
  const created = ghJson("POST", `repos/${repo}/issues`, { title: SHOWCASE_TITLE, body, labels: [SHOWCASE_LABEL] }, spawn);
  if (!created.ok) throw new Error(`Failed to create showcase issue: ${created.stderr.trim()}`);
  const parsed = JSON.parse(created.stdout);
  const issue = { number: parsed.number, nodeId: parsed.node_id, body, url: parsed.html_url };
  log(`[contributors:issue] created issue #${issue.number}: ${issue.url}`);

  const pinRes = runGh([
    "api",
    "graphql",
    "-f",
    "query=mutation($id:ID!){ pinIssue(input:{issueId:$id}){ issue{ number } } }",
    "-f",
    `id=${issue.nodeId}`,
  ], { spawn });
  log(pinRes.ok ? `[contributors:issue] pinned issue #${issue.number}` : `[contributors:issue] warning: pinIssue failed: ${pinRes.stderr.trim()}`);

  const lockRes = runGh(["api", "-X", "PUT", `repos/${repo}/issues/${issue.number}/lock`], { spawn });
  log(lockRes.ok ? `[contributors:issue] locked issue #${issue.number}` : `[contributors:issue] warning: lock failed: ${lockRes.stderr.trim()}`);
  return issue;
}

function writeBody({ repo, issue, body, spawn }) {
  let last = null;
  for (let attempt = 0; attempt < BODY_WRITE_ATTEMPTS; attempt += 1) {
    last = ghJson("PATCH", `repos/${repo}/issues/${issue.number}`, { body }, spawn);
    if (last.ok) {
      issue.body = body;
      return last;
    }
  }
  return last;
}

export function applyShowcaseIssue({
  repo,
  existingIssue,
  renderWithMentioned,
  batches,
  initialMentioned,
  spawn = spawnSync,
  log = console.log,
}) {
  const issue = existingIssue
    ? { ...existingIssue }
    : createShowcaseIssue({ repo, body: renderWithMentioned(initialMentioned), spawn, log });

  let mentioned = [...initialMentioned];
  for (let i = 0; i < batches.length; i += 1) {
    const reserved = [...mentioned, ...batches[i].map((entry) => entry.login)];
    const recorded = writeBody({ repo, issue, body: renderWithMentioned(reserved), spawn });
    if (!recorded.ok) {
      throw new Error(`Could not record welcome batch ${i + 1}/${batches.length} in issue #${issue.number}; nobody in it was mentioned: ${recorded.stderr.trim()}`);
    }
    const commentBody = renderWelcomeComment(batches[i], { batchIndex: i, totalBatches: batches.length });
    const posted = ghJson("POST", `repos/${repo}/issues/${issue.number}/comments`, { body: commentBody }, spawn);
    if (!posted.ok) {
      const rolledBack = writeBody({ repo, issue, body: renderWithMentioned(mentioned), spawn });
      const state = rolledBack.ok ? "its record was rolled back" : "its record stays, so these users will not be mentioned automatically";
      throw new Error(`Failed to post welcome comment batch ${i + 1}/${batches.length} (${state}): ${posted.stderr.trim()}`);
    }
    mentioned = reserved;
    log(`[contributors:issue] posted welcome comment ${i + 1}/${batches.length} (${batches[i].length} user(s))`);
  }

  const finalBody = renderWithMentioned(mentioned);
  if (finalBody === issue.body) {
    log(`[contributors:issue] issue #${issue.number} body unchanged`);
  } else {
    const updated = writeBody({ repo, issue, body: finalBody, spawn });
    if (!updated.ok) throw new Error(`Failed to update issue #${issue.number} after ${BODY_WRITE_ATTEMPTS} attempts: ${updated.stderr.trim()}`);
    log(`[contributors:issue] updated issue #${issue.number} body`);
  }
  return { issue, mentionedCount: mentioned.length };
}
