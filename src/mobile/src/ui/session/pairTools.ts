import type { Block, Message, ToolResultBlock } from "./MessageView.tsx";

export function pairTools(messages: Message[]): Message[] {
  const results = new Map<string, ToolResultBlock>();
  for (const message of messages) for (const block of message.blocks) if (block.kind === "toolResult" && block.callId) results.set(block.callId, block);
  const used = new Set<string>();
  const paired = messages.map((message) => ({
    ...message,
    blocks: message.blocks.map((block): Block => {
      if (block.kind !== "toolUse") return block;
      const result = block.callId ? results.get(block.callId) : undefined;
      if (result && block.callId) used.add(block.callId);
      return { kind: "tool", name: block.name, input: block.input, ...(block.edit ? { edit: block.edit } : {}), result };
    }),
  }));
  return paired.map((message) => ({
    ...message,
    blocks: message.blocks.flatMap((block): Block[] => {
      if (block.kind !== "toolResult") return [block];
      if (block.callId && used.has(block.callId)) return [];
      if (!block.output.trim() && !block.isError) return [];
      return [{ kind: "tool", name: block.name ?? "", result: block }];
    }),
  }));
}
