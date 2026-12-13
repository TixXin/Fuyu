import type { TextKey } from "../../i18n/zh.ts";
import type { Message, ToolBlock } from "./MessageView.tsx";
import { pairTools } from "./pairTools.ts";
import { toolLabel, type ToolLabel } from "./toolLabel.ts";
import { durationParts } from "./turns.ts";

const WORKING_VERB: Partial<Record<TextKey, TextKey>> = {
  toolRan: "workingToolRun",
  toolRead: "workingToolRead",
  toolEdited: "workingToolEdit",
  toolWrote: "workingToolWrite",
  toolSearched: "workingToolSearch",
  toolFetched: "workingToolFetch",
  toolWebSearched: "workingToolWebSearch",
  toolAgent: "workingToolAgent",
  toolTodos: "workingToolTodos",
  toolListed: "workingToolList",
};

export type WorkingActivityInput = {
  working: boolean;
  messages: Message[] | null;
  turnStartedAt?: number;
  hasStreamDraft: boolean;
  now: number;
};

export type WorkingActivity = {
  tool: ToolLabel | null;
  toolRunning: boolean;
  startedAt: number | null;
  elapsed: { minutes: number; seconds: number } | null;
};

function startsTurn(message: Message): boolean {
  return message.role === "user" && message.blocks.some((block) => block.kind === "text" && block.text.trim().length > 0);
}

function labelOf(block: ToolBlock): ToolLabel {
  const found = toolLabel(block.name, block.input);
  const path = block.edit?.path.split(/[\\/]/).filter(Boolean).at(-1);
  return found.target || !path ? found : { ...found, verb: found.verb ?? "toolEdited", target: path };
}

export function workingVerbKey(verb: TextKey | null): TextKey | null {
  return verb ? (WORKING_VERB[verb] ?? null) : null;
}

export function deriveWorkingActivity(input: WorkingActivityInput): WorkingActivity | null {
  if (!input.working || input.hasStreamDraft) return null;
  const paired = input.messages ? pairTools(input.messages) : [];
  let turnStartIndex = 0;
  for (let i = paired.length - 1; i >= 0; i -= 1) {
    if (startsTurn(paired[i])) {
      turnStartIndex = i;
      break;
    }
  }
  const currentTurn = paired.slice(turnStartIndex);
  let latestTool: ToolBlock | null = null;
  let runningTool: ToolBlock | null = null;
  for (let i = currentTurn.length - 1; i >= 0; i -= 1) {
    const blocks = currentTurn[i].blocks;
    for (let j = blocks.length - 1; j >= 0; j -= 1) {
      const block = blocks[j];
      if (block.kind !== "tool") continue;
      if (!latestTool) latestTool = block;
      if (!block.result && !runningTool) runningTool = block;
      if (latestTool && runningTool) break;
    }
    if (latestTool && runningTool) break;
  }
  const picked = runningTool ?? latestTool;
  const fallbackStart = currentTurn.find((message) => typeof message.timestamp === "number" && Number.isFinite(message.timestamp))?.timestamp;
  const startedAt =
    typeof input.turnStartedAt === "number" && Number.isFinite(input.turnStartedAt)
      ? input.turnStartedAt
      : typeof fallbackStart === "number"
        ? fallbackStart
        : null;
  const elapsed = startedAt !== null ? durationParts(startedAt, input.now) : null;
  return {
    tool: picked ? labelOf(picked) : null,
    toolRunning: Boolean(runningTool),
    startedAt,
    elapsed,
  };
}
