import { AGENT_DISPLAY_NAMES } from "../../../../../packages/mobile-client/src/agentNames.mjs";

const NAMES = AGENT_DISPLAY_NAMES as Record<string, string>;

export const KNOWN_PROVIDERS: string[] = Object.keys(NAMES);

export function providerLabel(provider: string): string {
  return NAMES[provider] ?? provider;
}
