import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { normalizeAsks, type AgentAsk, type AgentAskReply } from "./askModel";

export const AGENT_ASKS_EVENT = "local-api-asks";

export function getAgentAsks(): Promise<AgentAsk[]> {
  return invoke<unknown>("get_local_api_asks").then(normalizeAsks);
}

export function answerAgentAsk(id: number, reply: AgentAskReply) {
  return invoke<void>("answer_local_api_ask", { id, option: reply.option, text: reply.text });
}

export function closeAgentAsk(id: number, declined: boolean) {
  return invoke<void>("close_local_api_ask", { id, declined });
}

export function listenAgentAsks(onAsks: (asks: AgentAsk[]) => void): Promise<UnlistenFn> {
  return listen<unknown>(AGENT_ASKS_EVENT, (event) => onAsks(normalizeAsks(event.payload)));
}
