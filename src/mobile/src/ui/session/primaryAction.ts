export type PrimaryAction = "send" | "queue" | "stop" | "voice" | "idle";

export type PrimaryInput = {
  hasText: boolean;
  hasAttachments?: boolean;
  working: boolean;
  canStop: boolean;
  canVoice: boolean;
  locked: boolean;
};

export function primaryAction({ hasText, hasAttachments = false, working, canStop, canVoice, locked }: PrimaryInput): PrimaryAction {
  if (locked) return "idle";
  if (hasText || hasAttachments) return working ? "queue" : "send";
  if (working) return canStop ? "stop" : "idle";
  return canVoice ? "voice" : "idle";
}
