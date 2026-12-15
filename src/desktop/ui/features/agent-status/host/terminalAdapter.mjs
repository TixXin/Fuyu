export const TERMINAL_ADAPTER_ID = "fuyu.terminal";

const DESKTOP_APP = "terminal";

export function createTerminalAdapter(callRust) {
  return Object.freeze({
    id: TERMINAL_ADAPTER_ID,
    provider: "*",
    priority: 0,
    needsUnlock: true,
    switchEffort: null,
    match(session) {
      if (session?.desktopApp !== DESKTOP_APP) return false;
      return { matched: true, needsUnlock: session.screenLocked === true, bringsToFront: true };
    },
    async sendPrompt(params) {
      if (params.allowForegroundFallback !== true) {
        return {
          accepted: false,
          errorCode: "FOREGROUND_NOT_ALLOWED",
          message: "replying to a terminal session brings the terminal window to the front, which this request did not allow",
        };
      }
      const result = await callRust("agents.control.sendTerminal", {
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
