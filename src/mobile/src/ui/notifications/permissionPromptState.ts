export type PromptMode = "hidden" | "ask" | "denied";

export function resolvePromptMode(input: {
  ready: boolean;
  supported: boolean;
  permission: string;
  enabled: boolean;
  promptDismissed: boolean;
  sawApproval: boolean;
  onboarded: boolean;
  onSupportedTab: boolean;
  deniedFeedback: boolean;
}): PromptMode {
  if (!input.ready || !input.supported || !input.onboarded || !input.onSupportedTab || input.enabled) return "hidden";
  if (input.deniedFeedback && input.permission === "denied") return "denied";
  if (input.permission === "denied" || input.promptDismissed || !input.sawApproval) return "hidden";
  return "ask";
}

export function resolvePromptMaxHeight(input: {
  windowHeight: number;
  topInset: number;
  bottomOffset: number;
}): number {
  const height = Number.isFinite(input.windowHeight) && input.windowHeight > 0 ? input.windowHeight : 844;
  const top = Number.isFinite(input.topInset) && input.topInset > 0 ? input.topInset : 0;
  const bottom = Number.isFinite(input.bottomOffset) && input.bottomOffset > 0 ? input.bottomOffset : 72;
  const available = Math.round(height - top - bottom - 24);
  const share = Math.round(height * 0.56);
  return Math.max(180, Math.min(share, available));
}

export function shouldStackPromptActions(fontScale: number, windowWidth: number): boolean {
  const large = Number.isFinite(fontScale) && fontScale >= 1.35;
  const narrow = Number.isFinite(windowWidth) && windowWidth > 0 && windowWidth < 360;
  return large || narrow;
}
