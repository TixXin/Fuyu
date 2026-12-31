export type ScreenshotSource = { app: string; title: string | null; url: string | null };

export type AgentMessageText = { source: string };

const stripNul = (value: string) => value.replace(/\0/g, "");

export function sourceLine(source: ScreenshotSource | null | undefined) {
  const app = source?.app ? stripNul(source.app) : "";
  if (!app) return null;
  const title = source?.title ? stripNul(source.title) : "";
  return title ? `${app} — ${title}` : app;
}

export function agentMessage(path: string, options: { instruction?: string; source?: ScreenshotSource | null; text: AgentMessageText }) {
  const lines: string[] = [];
  const instruction = options.instruction ? stripNul(options.instruction).trim() : "";
  if (instruction) lines.push(instruction);
  const from = sourceLine(options.source);
  if (from) {
    lines.push(`${options.text.source}${from}`);
    const url = options.source?.url ? stripNul(options.source.url) : "";
    if (url) lines.push(url);
  }
  if (lines.length === 0) return null;
  lines.push(`"${stripNul(path)}"`);
  return lines.join("\n");
}
