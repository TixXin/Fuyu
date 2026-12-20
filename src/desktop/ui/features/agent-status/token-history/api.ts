import { invoke } from "@tauri-apps/api/core";

export type TokenCounts = {
  input: number;
  output: number;
  cacheWrite: number;
  cacheRead: number;
};

export type TokenHistoryDay = {
  date: string;
  claude: TokenCounts;
  codex: TokenCounts;
};

export type TokenHistoryResponse = {
  days: TokenHistoryDay[];
  updatedAt: number;
  scanning: boolean;
};

export function getAgentTokenHistory() {
  return invoke<TokenHistoryResponse>("get_agent_token_history");
}
