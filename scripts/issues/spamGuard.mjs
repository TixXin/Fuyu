#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const TRUSTED_ASSOCIATIONS = new Set(["OWNER", "MEMBER", "COLLABORATOR"]);
const TRUSTED_LOGINS = new Set(["tixxin", "shenglin1001", "github-actions[bot]"]);

const HTML_COMMENT_RE = /<!--[\s\S]*?-->/g;
const INVISIBLE_CHARS_RE = /[\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g;
const CTRL_CHARS_RE = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/g;

const PS_EXEC_RE = /\b(?:iex|Invoke-Expression)\b/i;
const PS_FETCH_OR_DECODE_RE =
  /\b(?:irm|iwr|Invoke-RestMethod|Invoke-WebRequest|DownloadString|DownloadData|DownloadFile|Start-BitsTransfer|FromBase64String)\b|Net\.WebClient/i;
const PS_FORMAT_OBFUSCATION_RE = /(["'])\s*\{0\}[^"'\n]{0,120}\1\s*-f\b/i;
const PS_ENCODED_CMD_RE =
  /\b(?:powershell|pwsh)(?:\.exe)?\b[^\n]{0,160}\s-(?:e|ec|enc|encodedcommand)\s+[A-Za-z0-9+/=]{20,}/i;
const PS_SCRIPTBLOCK_CREATE_RE =
  /\[scriptblock\]::Create\([\s\S]{0,240}(?:FromBase64String|Invoke-RestMethod|Invoke-WebRequest|\birm\b|\biwr\b)/i;
const CLICKFIX_LURE_RE =
  /(?:Win\s*\+\s*[XR]|Windows PowerShell)[\s\S]{0,260}\bpaste\s+the\s+(?:code|command|script)\b|\bpaste\s+the\s+(?:code|command|script)\s+above\b[\s\S]{0,220}\b(?:PowerShell|Terminal|Run)\b/i;
const CLICKFIX_PAYLOAD_RE =
  /\b(?:iex|irm|iwr|Invoke-Expression|Invoke-RestMethod|mshta|certutil|regsvr32|powershell|pwsh|curl|wget)\b/i;
const WINDOWS_LOLBIN_RE =
  /\bmshta(?:\.exe)?\s+(?:https?:\/\/|vbscript:|javascript:)|\bregsvr32(?:\.exe)?\s+[^\n]*\/i:https?:\/\/|\bcertutil(?:\.exe)?\s+[^\n]*-urlcache\b/i;
const DECODED_PIPE_SHELL_RE =
  /(?:base64\s+(?:-d|--decode)|openssl\s+enc\s+-d)[^\n|]{0,160}\|\s*(?:sudo\s+)?(?:ba|z)?sh\b/i;
const UNTRUSTED_CURL_PIPE_SHELL_RE =
  /\b(?:curl|wget)\b[^\n|]{0,200}https?:\/\/(?!(?:sh\.rustup\.rs|get\.pnpm\.io|brew\.sh|raw\.githubusercontent\.com\/nvm-sh\/)\b)[^\s|"'`]+[^\n|]{0,120}\|\s*(?:sudo\s+)?(?:ba|z)?sh\b/i;

const PROMPT_INJECTION_RE =
  /\bignore\s+(?:all\s+)?(?:previous|prior|above)\s+instructions\b|\byou\s+are\s+now\s+in\s+developer\s+mode\b/i;
const HIDDEN_DIRECTIVE_RE =
  /<!--[\s\S]*?\b(?:ignore\s+previous|system\s*:|assistant\s*:|run_command|Invoke-Expression|powershell|curl|wget)\b[\s\S]*?-->/i;

export function isTrustedAuthor({ association = "", login = "", repoOwner = "TixXin" } = {}) {
  const assoc = String(association ?? "").trim().toUpperCase();
  if (TRUSTED_ASSOCIATIONS.has(assoc)) return true;
  const user = String(login ?? "").trim().toLowerCase();
  if (!user) return false;
  if (TRUSTED_LOGINS.has(user)) return true;
  const owner = String(repoOwner ?? "").trim().toLowerCase();
  return Boolean(owner) && user === owner;
}

export function sanitizeIssueText(text) {
  return String(text ?? "")
    .replace(HTML_COMMENT_RE, "")
    .replace(INVISIBLE_CHARS_RE, "")
    .replace(CTRL_CHARS_RE, "")
    .trim();
}

function detectInVariants(variants, fn) {
  return variants.some((v) => fn(v));
}

export function classifyUntrustedComment(body, meta = {}) {
  if (isTrustedAuthor(meta)) {
    return { trusted: true, malicious: false, suspicious: false, reasons: [] };
  }
  const raw = String(body ?? "");
  const stripped = sanitizeIssueText(raw);
  const variants = raw === stripped ? [raw] : [raw, stripped];
  const reasons = [];

  if (
    detectInVariants(
      variants,
      (v) => PS_EXEC_RE.test(v) && (PS_FETCH_OR_DECODE_RE.test(v) || PS_FORMAT_OBFUSCATION_RE.test(v)),
    )
  ) {
    reasons.push("ps-download-exec");
  }
  if (detectInVariants(variants, (v) => PS_ENCODED_CMD_RE.test(v) || PS_SCRIPTBLOCK_CREATE_RE.test(v))) {
    reasons.push("ps-encoded-exec");
  }
  if (detectInVariants(variants, (v) => CLICKFIX_LURE_RE.test(v) && CLICKFIX_PAYLOAD_RE.test(v))) {
    reasons.push("clickfix-lure");
  }
  if (detectInVariants(variants, (v) => WINDOWS_LOLBIN_RE.test(v))) {
    reasons.push("windows-lolbin");
  }
  if (detectInVariants(variants, (v) => DECODED_PIPE_SHELL_RE.test(v) || UNTRUSTED_CURL_PIPE_SHELL_RE.test(v))) {
    reasons.push("pipe-to-shell");
  }

  if (reasons.length > 0) {
    return { trusted: false, malicious: true, suspicious: true, reasons };
  }

  const suspiciousReasons = [];
  if (HIDDEN_DIRECTIVE_RE.test(raw) || detectInVariants(variants, (v) => PROMPT_INJECTION_RE.test(v))) {
    suspiciousReasons.push("prompt-injection");
  }
  if (
    detectInVariants(
      variants,
      (v) => PS_EXEC_RE.test(v) || PS_FETCH_OR_DECODE_RE.test(v) || PS_FORMAT_OBFUSCATION_RE.test(v),
    )
  ) {
    suspiciousReasons.push("untrusted-shell-exec");
  }

  return {
    trusted: false,
    malicious: false,
    suspicious: suspiciousReasons.length > 0,
    reasons: suspiciousReasons,
  };
}

export function commentRestId(comment) {
  if (Number.isInteger(comment?.databaseId) && comment.databaseId > 0) return comment.databaseId;
  if (Number.isInteger(comment?.id) && comment.id > 0) return comment.id;
  if (typeof comment?.id === "string" && /^\d+$/.test(comment.id)) return Number(comment.id);
  const url = String(comment?.url ?? comment?.html_url ?? "");
  const match = url.match(/#issuecomment-(\d+)\b/) || url.match(/\/issues\/comments\/(\d+)\b/);
  return match ? Number(match[1]) : null;
}

export function pruneMaliciousComments(
  issues,
  {
    repo = "TixXin/fuyu",
    deleteComment = (targetRepo, id) =>
      execFileSync("gh", ["api", "-X", "DELETE", `repos/${targetRepo}/issues/comments/${id}`], { stdio: "ignore" }),
    blockUser = (login) =>
      execFileSync("gh", ["api", "-X", "PUT", `/user/blocks/${login}`], { stdio: "ignore" }),
    log = console.error,
  } = {},
) {
  const repoOwner = repo.split("/")[0] ?? "TixXin";
  const removed = [];
  for (const issue of issues ?? []) {
    if (!Array.isArray(issue?.comments) || !issue.comments.length) continue;
    const kept = [];
    for (const comment of issue.comments) {
      const login = comment?.author?.login ?? comment?.user?.login ?? "";
      const association = comment?.authorAssociation ?? comment?.author_association ?? "";
      const verdict = classifyUntrustedComment(comment?.body ?? "", { association, login, repoOwner });
      if (!verdict.malicious) {
        kept.push(comment);
        continue;
      }
      const id = commentRestId(comment);
      if (!id || !deleteComment) {
        kept.push(comment);
        continue;
      }
      try {
        deleteComment(repo, id);
        if (login && blockUser) {
          try {
            blockUser(login);
          } catch {}
        }
        removed.push({ issue: issue.number, id, login, reasons: verdict.reasons });
        log(`[issues] 已自动删除 #${issue.number} 下 @${login || "?"} 的恶意投毒评论（${verdict.reasons.join(", ")}）`);
      } catch {
        kept.push(comment);
      }
    }
    issue.comments = kept;
  }
  return removed;
}

export function handleGitHubCommentEvent(
  event,
  {
    deleteComment = (repo, id) =>
      execFileSync("gh", ["api", "-X", "DELETE", `repos/${repo}/issues/comments/${id}`], { stdio: "ignore" }),
    log = console.log,
  } = {},
) {
  const comment = event?.comment;
  const repo = event?.repository?.full_name;
  if (!comment || !repo) return { deleted: false, reasons: [] };
  const login = comment.user?.login ?? comment.author?.login ?? "";
  const association = comment.author_association ?? comment.authorAssociation ?? "";
  const repoOwner = event.repository?.owner?.login ?? repo.split("/")[0] ?? "TixXin";
  const verdict = classifyUntrustedComment(comment.body ?? "", { association, login, repoOwner });
  if (!verdict.malicious) return { deleted: false, reasons: verdict.reasons };
  const id = commentRestId(comment);
  if (!id) return { deleted: false, reasons: verdict.reasons };
  deleteComment(repo, id);
  log(`[spam-guard] deleted malicious comment ${id} on ${repo}#${event?.issue?.number ?? "?"} by @${login} (${verdict.reasons.join(", ")})`);
  return { deleted: true, id, login, reasons: verdict.reasons };
}

function main(argv) {
  if (argv[0] !== "check-event") {
    throw new Error("usage: node scripts/issues/spamGuard.mjs check-event");
  }
  const eventPath = process.env.GITHUB_EVENT_PATH;
  if (!eventPath) throw new Error("GITHUB_EVENT_PATH is required");
  const event = JSON.parse(readFileSync(eventPath, "utf8"));
  handleGitHubCommentEvent(event);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(`[spam-guard] ${error.message}`);
    process.exit(1);
  }
}
