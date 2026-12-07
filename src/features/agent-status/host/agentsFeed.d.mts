import type { AgentSessions, AgentsChanged } from "@fuyu/plugin-services";

export const CHANGE_SETTLE_MS: number;
export function changedEvent(answer: AgentSessions | null | undefined): Required<AgentsChanged>;
export function changeKey(answer: AgentSessions | null | undefined): string;
export function createAgentsFeed(options: {
  read: () => Promise<AgentSessions>;
  emit: (event: Required<AgentsChanged>) => void;
  settleMs?: number;
}): {
  signal: () => void;
  remember: (state: AgentSessions) => void;
  setActive: (next: boolean) => void;
  stop: () => void;
};
