export const ANTIGRAVITY_DESKTOP_ADAPTER_ID = "fuyu.antigravity-desktop";

const PROVIDER = "antigravity";
const DESKTOP_APP = "antigravity";

export function createAntigravityDesktopAdapter(callRust) {
  return Object.freeze({
    id: ANTIGRAVITY_DESKTOP_ADAPTER_ID,
    provider: PROVIDER,
    priority: 0,
    needsUnlock: true,
    switchEffort: null,
    match(session) {
      if (session?.provider !== PROVIDER || session.desktopApp !== DESKTOP_APP) return false;
      if (session.reasonCode === "NO_ACCESSIBILITY") return false;
      const locked = session.screenLocked === true;
      return { matched: true, needsUnlock: locked, bringsToFront: true, ...(locked ? { reasonCode: "SCREEN_LOCKED" } : {}) };
    },
    async sendPrompt(params) {
      if (params.allowForegroundFallback !== true) {
        return {
          accepted: false,
          errorCode: "FOREGROUND_NOT_ALLOWED",
          message: "replying to an Antigravity desktop session brings Antigravity to the front, which this request did not allow",
        };
      }
      const result = await callRust("agents.control.sendAntigravity", {
        provider: params.provider,
        sessionId: params.sessionId,
        text: params.text,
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
