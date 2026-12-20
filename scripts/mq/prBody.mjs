const LIST_ITEM = /^\s*(?:[-*+]|\d+[.)])\s/;
const FENCE = /^\s*```/;
const TASK_FILE = /^docs\/tasks\/(?:0-archive\/)?[A-Z]\/([A-Z][0-9][0-9A-Za-z.]*)\.md$/;
const CLOSING_LINE = /^\s*(?:fixes|closes|resolves)\s+#[1-9]\d*\s*$/i;
const LAND_FOOTER_BLOCK = /\n*---\n由 `pnpm mq:land`[^\n]*\s*$/;

export function landFooter(branch) {
  return `由 \`pnpm mq:land\` 从 \`${branch}\` 开出，CI 通过后自动合入。`;
}

export function normalizeIssueList(closes = []) {
  const numbers = new Set();
  for (const item of closes) {
    const value = typeof item === "number" ? item : typeof item === "string" && /^[1-9]\d*$/.test(item.trim()) ? Number(item.trim()) : NaN;
    if (Number.isSafeInteger(value) && value > 0) numbers.add(value);
  }
  return [...numbers].sort((a, b) => a - b);
}

export function missingCloses(text, closes = []) {
  const source = String(text ?? "");
  return normalizeIssueList(closes).filter((number) => !new RegExp(`(?:^|[^\\w])(?:fixes|closes|resolves)\\s+#${number}(?!\\d)`, "i").test(source));
}

function appendClosingBlock(content, numbers) {
  if (!numbers.length) return content;
  const block = numbers.map((number) => `Closes #${number}`).join("\n");
  if (!content) return block;
  const lastLine = content.split("\n").at(-1) ?? "";
  const separator = CLOSING_LINE.test(lastLine) ? "\n" : "\n\n";
  return `${content}${separator}${block}`;
}

export function appendClosesToPrBody(body, closes = []) {
  const normalized = String(body ?? "").replace(/\r\n/g, "\n");
  const missing = missingCloses(normalized, closes);
  if (!missing.length) return body;
  const footer = LAND_FOOTER_BLOCK.exec(normalized);
  if (footer) {
    const before = normalized.slice(0, footer.index).trimEnd();
    const after = normalized.slice(footer.index).replace(/^\n+/, "");
    return `${appendClosingBlock(before, missing)}\n\n${after}`;
  }
  return appendClosingBlock(normalized.trimEnd(), missing);
}

export function stripClosesFromPrBody(body, keepOpen = []) {
  const kept = new Set(normalizeIssueList(keepOpen));
  if (!kept.size) return body;
  const normalized = String(body ?? "").replace(/\r\n/g, "\n");
  const footer = LAND_FOOTER_BLOCK.exec(normalized);
  const before = footer ? normalized.slice(0, footer.index) : normalized;
  const after = footer ? normalized.slice(footer.index).replace(/^\n+/, "") : "";
  let changed = false;
  const lines = before.split("\n").filter((line) => {
    const match = /^\s*(?:fixes|closes|resolves)\s+#([1-9]\d*)\s*$/i.exec(line);
    if (match && kept.has(Number(match[1]))) {
      changed = true;
      return false;
    }
    return true;
  });
  if (!changed) return body;
  const cleaned = lines.join("\n").replace(/\n{3,}/g, "\n\n").trimEnd();
  if (!footer) return cleaned;
  return cleaned ? `${cleaned}\n\n${after}` : after;
}

export function unwrap(text) {
  const out = [];
  let fenced = false;
  for (const raw of text.replace(/\r\n/g, "\n").trim().split("\n")) {
    const line = raw.trimEnd();
    if (FENCE.test(line)) fenced = !fenced;
    const previous = out.at(-1);
    const joins = !fenced && !FENCE.test(line) && line.trim() && !LIST_ITEM.test(line) && !/^\s*#/.test(line)
      && previous && !FENCE.test(previous) && !previous.startsWith("#");
    if (joins) out[out.length - 1] = `${previous} ${line.trim()}`;
    else out.push(fenced || !line.trim() ? line : line.trimStart().replace(/^(\d+[.)]|[-*+])\s+/, "$1 "));
  }
  return out.join("\n").replace(/\n{3,}/g, "\n\n");
}

export function taskIds(files) {
  return [...new Set(files.map((file) => TASK_FILE.exec(file.replaceAll("\\", "/"))?.[1]).filter(Boolean))].sort();
}

export function areas(files) {
  const groups = new Map();
  for (const file of files.map((name) => name.replaceAll("\\", "/"))) {
    const parts = file.split("/");
    const area = parts.length > 2 ? `${parts.slice(0, 2).join("/")}/` : parts.length === 2 ? `${parts[0]}/` : file;
    groups.set(area, (groups.get(area) ?? 0) + 1);
  }
  return [...groups].sort(([a], [b]) => a.localeCompare(b)).map(([area, count]) => (count > 1 ? `\`${area}\`（${count}）` : `\`${area}\``));
}

export function skeletonBody({ commits, files = [], branch, closes = [] }) {
  const tasks = taskIds(files);
  const notes = commits.filter(({ body }) => body.trim()).map(({ subject, body }) => `### ${subject}\n\n${unwrap(body)}`);
  const main = [
    "## 改了什么",
    "",
    "> land 时没有给中文说明（`pnpm mq:land --yes --body <文件>`），下面是从提交自动生成的。",
    "",
    ...commits.map(({ subject }) => `- \`${subject}\``),
    ...(files.length ? ["", "## 范围", "", areas(files).join("、")] : []),
    ...(tasks.length ? ["", "## 关联", "", `任务 ${tasks.join("、")}`] : []),
    ...(notes.length ? ["", "<details><summary>提交说明（英文）</summary>", "", notes.join("\n\n"), "", "</details>"] : []),
  ].join("\n");
  const missing = missingCloses(main, closes);
  return `${appendClosingBlock(main, missing)}\n\n---\n${landFooter(branch)}`;
}

export function writtenBody(text, branch, closes = []) {
  const cleaned = text.replace(/\r\n/g, "\n").trim();
  const missing = missingCloses(cleaned, closes);
  return `${appendClosingBlock(cleaned, missing)}\n\n---\n${landFooter(branch)}`;
}
