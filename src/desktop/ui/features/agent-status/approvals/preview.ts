export type ApprovalPreview = {
  kind: "command" | "file" | "url" | "input";
  text: string;
  note: string | null;
};

const MAX_INPUT_CHARS = 600;

const FILE_KEYS = ["file_path", "notebook_path", "path"];

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function text(value: unknown): string | null {
  return typeof value === "string" && value.trim() ? value : null;
}

function commandText(value: unknown): string | null {
  if (Array.isArray(value)) {
    const parts = value.filter((part): part is string => typeof part === "string");
    return parts.length ? parts.join(" ") : null;
  }
  return text(value);
}

export function approvalPreview(toolInput: unknown): ApprovalPreview {
  const input = record(toolInput);
  const note = text(input.description);
  const command = commandText(input.command) ?? commandText(input.cmd) ?? commandText(input.CommandLine);
  if (command) return { kind: "command", text: command, note };
  for (const key of FILE_KEYS) {
    const file = text(input[key]);
    if (file) return { kind: "file", text: file, note };
  }
  const url = text(input.url) ?? text(input.query);
  if (url) return { kind: "url", text: url, note };
  let raw: string;
  try {
    raw = JSON.stringify(toolInput) ?? "";
  } catch {
    raw = String(toolInput);
  }
  return { kind: "input", text: raw.length > MAX_INPUT_CHARS ? `${raw.slice(0, MAX_INPUT_CHARS)}…` : raw, note };
}

const UNSEEN =
  /[^\S ]|[\u0000-\u001F\u007F-\u009F\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180B-\u180F\u200B-\u200F\u202A-\u202E\u2060-\u206F\u2800\u3164\uFE00-\uFE0E\uFEFF\uFFA0\uFFF9-\uFFFB\u{E0000}-\u{E007F}\u{E0100}-\u{E01EF}]| {8}/u;

function ruleText(value: unknown): string | null {
  const written = text(value);
  return written && !UNSEEN.test(written) ? written : null;
}

export function alwaysAllowRules(suggestions: unknown): string[] {
  if (!Array.isArray(suggestions)) return [];
  return suggestions.flatMap((suggestion) => {
    const entry = record(suggestion);
    if (entry.type !== "addRules" || entry.behavior !== "allow" || !Array.isArray(entry.rules)) return [];
    return entry.rules.flatMap((item) => {
      const rule = record(item);
      const tool = ruleText(rule.toolName);
      if (!tool) return [];
      if (!("ruleContent" in rule)) return [tool];
      const content = ruleText(rule.ruleContent);
      return content ? [`${tool}(${content})`] : [];
    });
  });
}
