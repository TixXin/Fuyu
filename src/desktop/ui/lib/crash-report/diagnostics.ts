export const DIAGNOSTIC_ACK_STORAGE_KEY = "fuyu-crash-notice-ack-at";
export const GITHUB_ISSUES_NEW_URL = "https://github.com/TixXin/Fuyu/issues/new";
const MAX_ISSUE_BODY_CHARS = 3600;

export type DiagnosticSummary = {
  markdown: string;
  fingerprint: string;
  latestCrashAtMs: number | null;
  latestLogFile: string | null;
  logFiles: string[];
};

export function parseAckTimestamp(raw: string | null | undefined): number | null {
  if (typeof raw !== "string") return null;
  const parsed = Number(raw.trim());
  return Number.isFinite(parsed) && parsed > 0 ? Math.floor(parsed) : null;
}

export function shouldShowRecentCrashNotice(
  latestCrashAtMs: number | null | undefined,
  ackAtMs: number | null,
): boolean {
  if (typeof latestCrashAtMs !== "number" || !Number.isFinite(latestCrashAtMs) || latestCrashAtMs <= 0) {
    return false;
  }
  if (ackAtMs === null) return true;
  return latestCrashAtMs > ackAtMs;
}

export function buildPrefilledIssueUrl(
  summary: Pick<DiagnosticSummary, "markdown" | "fingerprint" | "latestLogFile">,
  locale: "zh-CN" | "en",
  extraError?: string | null,
): string {
  const zh = locale !== "en";
  const target = summary.latestLogFile?.trim() || summary.fingerprint.trim() || "Fuyu";
  const title = zh ? `[崩溃反馈] ${target}` : `[Crash report] ${target}`;
  const intro = zh
    ? "### 发生了什么\n请简述触发前的操作步骤：\n"
    : "### What happened\nBriefly describe what you were doing before this happened:\n";
  const errorBlock = extraError?.trim()
    ? (zh ? `\n### 界面报错\n\`\`\`text\n${extraError.trim()}\n\`\`\`\n` : `\n### Window error\n\`\`\`text\n${extraError.trim()}\n\`\`\`\n`)
    : "";
  const header = zh ? "\n### 脱敏诊断摘要\n" : "\n### Sanitized diagnostic summary\n";
  const tailNote = zh
    ? "\n\n_(摘要较长已截断，完整摘要已复制到剪贴板，可直接粘贴补充)_"
    : "\n\n_(Summary truncated for URL length; the full summary has been copied to your clipboard so you can paste it here.)_";

  const prefix = `${intro}${errorBlock}${header}`;
  const budget = Math.max(200, MAX_ISSUE_BODY_CHARS - prefix.length);
  const rawMd = summary.markdown.trim();
  const bodyMd = rawMd.length <= budget
    ? rawMd
    : `${rawMd.slice(0, Math.max(0, budget - tailNote.length)).trimEnd()}${tailNote}`;

  const params = new URLSearchParams({
    title,
    body: `${prefix}${bodyMd}`,
  });
  return `${GITHUB_ISSUES_NEW_URL}?${params.toString()}`;
}
