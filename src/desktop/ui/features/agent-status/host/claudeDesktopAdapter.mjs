export const CLAUDE_DESKTOP_ADAPTER_ID = "fuyu.claude-desktop";

const PROVIDER = "claudeCode";
const DESKTOP_APP = "claude";

export function createClaudeDesktopAdapter(callRust) {
  return Object.freeze({
    id: CLAUDE_DESKTOP_ADAPTER_ID,
    provider: PROVIDER,
    priority: 0,
    needsUnlock: true,
    switchEffort: null,
    match(session) {
      if (session?.provider !== PROVIDER || session.desktopApp !== DESKTOP_APP) return false;
      if (session.reasonCode === "NO_ACCESSIBILITY") return false;
      const locked = session.screenLocked === true;
      return { matched: true, needsUnlock: locked, bringsToFront: true, canSteer: true, ...(locked ? { reasonCode: "SCREEN_LOCKED" } : {}) };
    },
    async sendPrompt(params) {
      if (params.allowForegroundFallback !== true) {
        return {
          accepted: false,
          errorCode: "FOREGROUND_NOT_ALLOWED",
          message: "replying to a Claude desktop session brings Claude to the front, which this request did not allow",
        };
      }
      const result = await callRust("agents.control.sendDesktop", {
        provider: params.provider,
        sessionId: params.sessionId,
        text: params.text,
        ...(params.steer === true ? { steer: true } : {}),
      });
      return {
        accepted: result?.accepted === true,
        ...(typeof result?.mode === "string" ? { mode: result.mode } : {}),
        ...(typeof result?.errorCode === "string" ? { errorCode: result.errorCode } : {}),
        ...(typeof result?.message === "string" ? { message: result.message } : {}),
      };
    },
  });
}

export async function matchBuiltinAdapter(adapters, session) {
  if (session?.reasonCode === "NO_ACCESSIBILITY") return null;
  for (const adapter of adapters) {
    if (adapter.provider !== "*" && adapter.provider !== session.provider) continue;
    const outcome = await adapter.match(session);
    if (outcome && outcome.matched === true) {
      return {
        adapter,
        canSwitchEffort: false,
        effortOptions: undefined,
        needsUnlock: outcome.needsUnlock === true,
        bringsToFront: outcome.bringsToFront === true,
        canSteer: outcome.canSteer === true,
        ...(typeof outcome.reasonCode === "string" && outcome.reasonCode ? { reasonCode: outcome.reasonCode } : {}),
      };
    }
  }
  return null;
}
