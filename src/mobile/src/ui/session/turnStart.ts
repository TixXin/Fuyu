import type { Message } from "./MessageView.tsx";

export function startsTurn(message: Message): boolean {
  return message.role === "user" && message.blocks.some((block) => block.kind === "text" && block.text.trim().length > 0);
}
