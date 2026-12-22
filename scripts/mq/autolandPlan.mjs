export const DEFAULTS = { maxAgeMinutes: 60, maxCommits: 10 };
export const PROTECTED = /^(\.github\/|scripts\/(mq|heavy|release|gate|githooks)\/)|(^|\/)capabilities\//;
export const RUST = /^src\/desktop\/tauri\//;
export const GATED = /^(src\/desktop\/ui\/features\/(agent-status|clipboard)\/host\/|packages\/plugin-base\/src\/host\/|plugins\/v3\/official\/mobile-bridge\/src\/|src\/desktop\/tauri\/(.*\/)?capabilities\/)/;
const HOLD = /等[^。；，,]*修完/;

export function autolandRequest(args) {
  const options = { ...DEFAULTS, dryRun: false, install: false, uninstall: false };
  const number = (value, flag) => {
    const parsed = Number(value);
    return Number.isInteger(parsed) && parsed > 0 ? parsed : { error: `${flag} 后面写一个正整数。` };
  };
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === "--dry-run") options.dryRun = true;
    else if (arg === "--peer-offline") options.peerOffline = true;
    else if (arg === "--install") options.install = true;
    else if (arg === "--uninstall") options.uninstall = true;
    else if (arg === "--max-age" || arg === "--max-commits") {
      const value = number(args[++i], arg);
      if (value.error) return value;
      options[arg === "--max-age" ? "maxAgeMinutes" : "maxCommits"] = value;
    } else return { error: `autoland 不认识参数 ${arg}。用法：pnpm mq:autoland [--dry-run] [--max-age <分钟>] [--max-commits <个数>] [--peer-offline] [--install | --uninstall]` };
  }
  if (options.install && options.uninstall) return { error: "--install 和 --uninstall 只能写一个。" };
  return options;
}

export function batchDue(commits, { maxAgeMinutes, maxCommits }, now = Date.now(), kind = null) {
  if (!commits.length) return { due: false, reason: "没有没推的提交" };
  const ageMinutes = Math.max(0, Math.round((now - Math.min(...commits.map((commit) => commit.at))) / 60_000));
  if (kind?.verify) return { due: true, ageMinutes, reason: `这一批${kind.review ? "碰了受保护路径" : kind.gatedFiles?.length ? "要总管审" : "改了 Rust"}，不等攒批门槛（${commits.length} 个提交，最早的等了 ${ageMinutes} 分钟）` };
  if (commits.length >= maxCommits) return { due: true, ageMinutes, reason: `攒了 ${commits.length} 个提交（门槛 ${maxCommits}）` };
  if (ageMinutes >= maxAgeMinutes) return { due: true, ageMinutes, reason: `最早的提交等了 ${ageMinutes} 分钟（门槛 ${maxAgeMinutes}）` };
  return { due: false, ageMinutes, reason: `${commits.length} 个提交，最早的等了 ${ageMinutes} 分钟，还没到门槛（${maxCommits} 个或 ${maxAgeMinutes} 分钟）` };
}

export function v3Hold(markdown) {
  const text = (markdown ?? "").replace(/\r\n/g, "\n");
  const start = text.search(/^## 当前状态\s*$/m);
  if (start < 0) return null;
  const rest = text.slice(start).split("\n").slice(1);
  const end = rest.findIndex((line) => line.startsWith("## "));
  const section = (end < 0 ? rest : rest.slice(0, end)).join("\n");
  for (const [, bold] of section.matchAll(/\*\*([^*]+)\*\*/g)) {
    const hit = bold.match(HOLD);
    if (hit) return hit[0];
  }
  return null;
}

export function openReleasePr(prs) {
  return prs.find((pr) => /^land\/[^/]+\/release-/.test(pr.headRefName ?? "")) ?? null;
}

export function batchKind(files, { hostService = () => false } = {}) {
  const protectedFiles = files.filter((file) => PROTECTED.test(file));
  const gatedFiles = files.filter((file) => GATED.test(file) || (RUST.test(file) && hostService(file)));
  const verify = protectedFiles.length > 0 || gatedFiles.length > 0 || files.some((file) => RUST.test(file));
  return { verify, review: protectedFiles.length > 0, protectedFiles, gatedFiles };
}

export function mergedIssues(output) {
  const lines = output.replace(/\r\n/g, "\n").split("\n");
  const at = lines.findIndex((line) => /个 issue 开着/.test(line));
  if (at < 0) return [];
  const numbers = [];
  for (const line of lines.slice(at + 1)) {
    const match = line.match(/^\s+#(\d+)\s/);
    if (!match) break;
    numbers.push(Number(match[1]));
  }
  return [...new Set(numbers)];
}

export function mergedPr(output) {
  return Number(output.match(/PR #(\d+) 已合入/)?.[1]) || null;
}

export function failedChecks(output) {
  const lines = output.replace(/\r\n/g, "\n").split("\n");
  const at = lines.findIndex((line) => line.includes("检查没通过"));
  if (at < 0) return [];
  const names = [];
  for (const line of lines.slice(at + 1)) {
    const match = line.match(/^\s{2}(\S.*?)\s{2,}https?:\/\//);
    if (!match) break;
    names.push(match[1]);
  }
  return names;
}

const DONE_WORDS = /已完成|完成了|做完|已修复|修好|已合入|fixed|done|resolved|\b[0-9a-f]{7,40}\b/i;

export function hasDoneReply(comments, login) {
  return comments.some((comment) => comment?.author?.login === login && DONE_WORDS.test(comment.body ?? ""));
}

export function formatMinutes(minutes) {
  if (minutes < 60) return `${minutes} 分`;
  const hours = Math.floor(minutes / 60);
  return minutes % 60 ? `${hours} 小时 ${minutes % 60} 分` : `${hours} 小时`;
}

export function landLogRow({ date, machine, pr, commits, waitMinutes, tookMinutes, verifyRounds, fault }) {
  const cell = (value) => String(value).replace(/\|/g, "\\|").replace(/\n/g, " ");
  const took = tookMinutes === null ? "—" : formatMinutes(tookMinutes);
  return `| ${[date, machine, pr ? `#${pr}` : "—", commits, `约 ${formatMinutes(waitMinutes)}`, took, verifyRounds, fault || "无", "autoland"].map(cell).join(" | ")} |`;
}

export function insertLandLogRow(markdown, row) {
  const lines = markdown.split("\n");
  const at = lines.findIndex((line, index) => /^\|\s*日期\s*\|/.test(line) && /^\|[-|\s]+\|\s*$/.test(lines[index + 1] ?? ""));
  if (at < 0) return null;
  lines.splice(at + 2, 0, row);
  return lines.join("\n");
}
