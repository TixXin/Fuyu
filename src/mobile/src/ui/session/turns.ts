import type { Block, Message, ToolBlock } from "./MessageView.tsx";
import { toolCounts } from "./diffView.ts";
import { toolLabel } from "./toolLabel.ts";
import type { StreamDraft } from "./transcriptStream.ts";

export type FileChange = { path: string; added: number; removed: number; edits: ToolBlock[] };

export type WorkGroup = {
  kind: "work";
  id: string;
  steps: Block[];
  tools: number;
  failed: number;
  files: FileChange[];
  startedAt?: number;
  endedAt?: number;
  live: boolean;
};

export type TurnRow =
  | { kind: "message"; id: string; message: Message }
  | WorkGroup
  | { kind: "changes"; id: string; files: FileChange[] }
  | { kind: "stream"; id: string; draft: StreamDraft };

type Item = { block: Block; message: Message };

const WORK_KINDS = new Set<Block["kind"]>(["tool", "toolUse", "toolResult", "thinking"]);

export function startsTurn(message: Message): boolean {
  return message.role === "user" && message.blocks.some((block) => block.kind === "text" && block.text.trim().length > 0);
}

export function editPath(block: ToolBlock): string | null {
  if (block.edit?.path) return block.edit.path;
  const label = toolLabel(block.name, block.input);
  if (label.verb !== "toolEdited" && label.verb !== "toolWrote") return null;
  try {
    const record = block.input ? (JSON.parse(block.input) as Record<string, unknown>) : null;
    const path = record?.file_path ?? record?.path ?? record?.filePath ?? record?.target_file ?? record?.notebook_path;
    return typeof path === "string" && path ? path : label.target;
  } catch {
    return label.target;
  }
}

export function fileChanges(steps: Block[]): FileChange[] {
  const files = new Map<string, FileChange>();
  for (const step of steps) {
    if (step.kind !== "tool" || step.result?.isError) continue;
    const path = editPath(step);
    if (!path) continue;
    const counts = toolCounts(step);
    const entry = files.get(path) ?? { path, added: 0, removed: 0, edits: [] };
    entry.added += counts?.added ?? 0;
    entry.removed += counts?.removed ?? 0;
    entry.edits.push(step);
    files.set(path, entry);
  }
  return [...files.values()];
}

function messageRows(items: Item[], suffix: string): TurnRow[] {
  const rows: TurnRow[] = [];
  for (const item of items) {
    const last = rows[rows.length - 1];
    if (last?.kind === "message" && last.message.id === item.message.id) last.message = { ...last.message, blocks: [...last.message.blocks, item.block] };
    else rows.push({ kind: "message", id: `${item.message.id}${suffix}`, message: { ...item.message, blocks: [item.block] } });
  }
  return rows;
}

function hasVisibleStream(draft: StreamDraft | null | undefined): draft is StreamDraft {
  return Boolean(draft && (draft.text.trim().length > 0 || draft.thinking.trim().length > 0));
}

function streamRow(draft: StreamDraft, suffix: string): TurnRow {
  const id = draft.messageId ? `${draft.messageId}${suffix}` : `stream:${draft.streamId}`;
  return { kind: "stream", id, draft };
}

function turnRows(lead: Message | null, items: Item[], last: boolean, working: boolean, streamDraft: StreamDraft | null): TurnRow[] {
  const rows: TurnRow[] = lead ? [{ kind: "message", id: lead.id, message: lead }] : [];
  let lastWork = -1;
  items.forEach((item, index) => {
    if (WORK_KINDS.has(item.block.kind)) lastWork = index;
  });
  if (lastWork < 0) {
    const base = [...rows, ...messageRows(items, "")];
    if (last && streamDraft) base.push(streamRow(streamDraft, ""));
    return base;
  }
  const work = items.slice(0, lastWork + 1);
  const steps = work.map((item) => item.block).filter((block) => block.kind !== "text" || block.text.trim());
  const tools = steps.filter((block): block is ToolBlock => block.kind === "tool");
  const pending = tools.some((block) => !block.result);
  const files = fileChanges(steps);
  const startedAt = lead?.timestamp ?? work[0].message.timestamp;
  const endedAt = work[work.length - 1].message.timestamp;
  const group: WorkGroup = {
    kind: "work",
    id: `work:${lead?.id ?? work[0].message.id}`,
    steps,
    tools: tools.length,
    failed: tools.filter((block) => block.result?.isError).length,
    files,
    ...(typeof startedAt === "number" ? { startedAt } : {}),
    ...(typeof endedAt === "number" ? { endedAt } : {}),
    live: last && (working || pending),
  };
  rows.push(group, ...messageRows(items.slice(lastWork + 1), ":answer"));
  if (last && streamDraft) rows.push(streamRow(streamDraft, ":answer"));
  if (files.length > 0 && !group.live) rows.push({ kind: "changes", id: `changes:${group.id}`, files });
  return rows;
}

export function buildTurns(messages: Message[], working: boolean, streamDraft: StreamDraft | null = null): TurnRow[] {
  const activeDraft =
    hasVisibleStream(streamDraft) && !(streamDraft.messageId && messages.some((message) => message.id === streamDraft.messageId))
      ? streamDraft
      : null;
  const turns: { lead: Message | null; items: Item[] }[] = [];
  for (const message of messages) {
    if (startsTurn(message)) {
      turns.push({ lead: message, items: [] });
      continue;
    }
    if (turns.length === 0) turns.push({ lead: null, items: [] });
    const turn = turns[turns.length - 1];
    for (const block of message.blocks) turn.items.push({ block, message });
  }
  if (turns.length === 0) return activeDraft ? [streamRow(activeDraft, "")] : [];
  return turns.flatMap((turn, index) =>
    turnRows(turn.lead, turn.items, index === turns.length - 1, working, index === turns.length - 1 ? activeDraft : null),
  );
}

export function durationParts(start: number | undefined, end: number | undefined): { minutes: number; seconds: number } | null {
  if (typeof start !== "number" || typeof end !== "number" || !Number.isFinite(start) || !Number.isFinite(end) || end < start) return null;
  const total = Math.floor((end - start) / 1000);
  return { minutes: Math.floor(total / 60), seconds: total % 60 };
}
