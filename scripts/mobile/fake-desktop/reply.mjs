export const REPLY_MODES = [
  "cli",
  "agy-cli",
  "desktop",
  "terminal",
  "antigravity",
  "desktop-off",
  "unsupported",
  "accessibility",
  "automation",
  "extension",
  "no-channel",
  "stop-only",
  "locked",
  "old-desktop",
  "legacy-off",
  "fail",
];

const CLI_CAPS = {
  controlTier: "L1",
  canSendPrompt: true,
  needsUnlock: false,
  canInterrupt: true,
  channel: "claude-cli",
  canSwitchEffort: true,
  effortOptions: ["low", "medium", "high"],
  permissionModes: ["default", "acceptEdits", "plan"],
};
const AGY_CLI_CAPS = {
  controlTier: "L1",
  canSendPrompt: true,
  needsUnlock: false,
  canInterrupt: true,
  channel: "agy-cli",
  canSwitchEffort: true,
  effortOptions: ["none", "low", "medium", "high", "xhigh", "max"],
  permissionModes: ["default", "acceptEdits", "plan"],
};
const DESKTOP_CAPS = {
  controlTier: "L2",
  canSendPrompt: true,
  needsUnlock: false,
  canInterrupt: false,
  canSwitchEffort: false,
  adapterId: "fuyu.claude-desktop",
  bringsToFront: true,
};
const TERMINAL_CAPS = {
  controlTier: "L2",
  canSendPrompt: true,
  needsUnlock: false,
  canInterrupt: false,
  canSwitchEffort: false,
  adapterId: "fuyu.terminal",
  bringsToFront: true,
  canSteer: true,
};
const ANTIGRAVITY_CAPS = {
  controlTier: "L2",
  canSendPrompt: true,
  needsUnlock: false,
  canInterrupt: false,
  canSwitchEffort: false,
  adapterId: "fuyu.antigravity-desktop",
  bringsToFront: true,
};
const BLOCKED_L3_CAPS = {
  controlTier: "L3",
  canSendPrompt: false,
  needsUnlock: false,
  canInterrupt: false,
  canSwitchEffort: false,
};

const BLOCKED_MODES = new Map([
  ["unsupported", "UNSUPPORTED"],
  ["accessibility", "NO_ACCESSIBILITY"],
  ["automation", "NO_AUTOMATION"],
  ["extension", "NEEDS_IDE_EXTENSION"],
  ["no-channel", "NO_CONTROL_CHANNEL"],
  ["old-desktop", "DESKTOP_TOO_OLD"],
]);

export function replyCaps(reply, denied, options = {}) {
  const withReason = (caps, reasonCode) => (options.oldScenario === true || !reasonCode ? caps : { ...caps, reasonCode });
  if (reply.mode === "cli") return { ...CLI_CAPS, canSendPrompt: !denied };
  if (reply.mode === "agy-cli") return { ...AGY_CLI_CAPS, canSendPrompt: !denied };
  if (reply.mode === "terminal") return { ...TERMINAL_CAPS, canSendPrompt: !denied };
  if (reply.mode === "antigravity") return { ...ANTIGRAVITY_CAPS, canSendPrompt: !denied };
  if (reply.mode === "desktop-off") {
    return withReason({ ...DESKTOP_CAPS, canSendPrompt: false, needsDesktopControl: true }, "DESKTOP_CONTROL_NOT_GRANTED");
  }
  if (reply.mode === "legacy-off") return { ...BLOCKED_L3_CAPS };
  if (reply.mode === "locked") {
    return withReason({ ...DESKTOP_CAPS, canSendPrompt: !denied, needsUnlock: true }, "SCREEN_LOCKED");
  }
  if (reply.mode === "stop-only") return withReason({ ...BLOCKED_L3_CAPS, canInterrupt: true }, "UNSUPPORTED");
  const blockedCode = BLOCKED_MODES.get(reply.mode);
  if (blockedCode) return withReason({ ...BLOCKED_L3_CAPS }, blockedCode);
  return { ...DESKTOP_CAPS, canSendPrompt: !denied };
}

export function replyRefusal(reply, params) {
  if (reply.mode === "cli" || reply.mode === "agy-cli") return null;
  if (reply.mode === "locked") return { accepted: false, tierUsed: null, errorCode: "SCREEN_LOCKED", message: "computer is locked" };
  if (reply.mode === "desktop-off") {
    return { accepted: false, tierUsed: null, errorCode: "DESKTOP_CONTROL_NOT_GRANTED", message: "desktop control is off" };
  }
  if (reply.mode === "legacy-off" || BLOCKED_MODES.has(reply.mode) || reply.mode === "stop-only") {
    return { accepted: false, tierUsed: null, errorCode: BLOCKED_MODES.get(reply.mode) ?? "NO_CONTROL_CHANNEL", message: "cannot reply in this mode" };
  }
  if (params.allowForegroundFallback !== true) {
    return { accepted: false, tierUsed: null, errorCode: "FOREGROUND_NOT_ALLOWED", message: "the phone did not allow bringing the session window to the front" };
  }
  if (reply.mode === "fail") return { accepted: false, tierUsed: null, errorCode: reply.code, message: `fake desktop refused with ${reply.code}` };
  return null;
}
