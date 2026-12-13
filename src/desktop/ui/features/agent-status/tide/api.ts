import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { TideDay } from "../tide";

export const AGENT_TIDE_UPDATED_EVENT = "agent-tide-updated";

export function getAgentTide(): Promise<TideDay> {
  return invoke<TideDay>("get_agent_tide");
}

export function listenAgentTideUpdated(onChange: (tide: TideDay) => void) {
  return listen<TideDay>(AGENT_TIDE_UPDATED_EVENT, ({ payload }) => onChange(payload));
}
