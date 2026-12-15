export const REPLY_MODES = ["cli", "desktop", "desktop-off", "fail"];

const CLI_CAPS = { canSendPrompt: true, needsUnlock: false, canInterrupt: true, channel: "claude-cli", canSwitchEffort: true, effortOptions: ["low", "medium", "high"], permissionModes: ["default", "acceptEdits", "plan"] };
const DESKTOP_CAPS = { controlTier: "L2", canSendPrompt: true, needsUnlock: false, canInterrupt: false, canSwitchEffort: false, adapterId: "fuyu.claude-desktop", bringsToFront: true };

export function replyCaps(reply, denied) {
  if (reply.mode === "cli") return { ...CLI_CAPS, canSendPrompt: !denied };
  if (reply.mode === "desktop-off") return { ...DESKTOP_CAPS, canSendPrompt: false, needsDesktopControl: true };
  return { ...DESKTOP_CAPS, canSendPrompt: !denied };
}

export function replyRefusal(reply, params) {
  if (reply.mode === "cli") return null;
  if (reply.mode === "desktop-off") return { accepted: false, tierUsed: null, errorCode: "NO_CONTROL_CHANNEL", message: "desktop control is off" };
  if (params.allowForegroundFallback !== true) return { accepted: false, tierUsed: null, errorCode: "FOREGROUND_NOT_ALLOWED", message: "the phone did not allow bringing Claude to the front" };
  if (reply.mode === "fail") return { accepted: false, tierUsed: null, errorCode: reply.code, message: `fake desktop refused with ${reply.code}` };
  return null;
}
