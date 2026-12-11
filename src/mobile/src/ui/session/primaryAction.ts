export type PrimaryAction = "send" | "queue" | "stop" | "voice" | "idle";

export type PrimaryInput = { hasText: boolean; working: boolean; canStop: boolean; canVoice: boolean; locked: boolean };

export function primaryAction({ hasText, working, canStop, canVoice, locked }: PrimaryInput): PrimaryAction {
  if (locked) return "idle";
  if (hasText) return working ? "queue" : "send";
  if (working) return canStop ? "stop" : "idle";
  return canVoice ? "voice" : "idle";
}
