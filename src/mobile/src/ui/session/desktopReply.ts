import type { TextKey } from "../../i18n/zh.ts";

const REPLY_ERRORS: Record<string, TextKey> = {
  SCREEN_LOCKED: "replyErrLocked",
  NO_ACCESSIBILITY: "replyErrAccess",
  NO_AUTOMATION: "replyErrAutomation",
  APP_NOT_RUNNING: "replyErrNoApp",
  NO_DESKTOP_SESSION: "replyErrNoApp",
  SESSION_BUSY: "replyErrBusy",
  NOT_FRONT: "replyErrFocus",
  WRONG_SESSION: "replyErrFocus",
  NOT_IN_INPUT: "replyErrFocus",
  INPUT_NOT_EMPTY: "replyErrDraft",
  PASTE_FAILED: "replyErrPaste",
  FOCUS_LOST: "replyErrFocusLost",
  DELIVERY_FAILED: "replyErrNotStarted",
  FOREGROUND_NOT_ALLOWED: "sessionNeedsDesktopControl",
  DESKTOP_CONTROL_NOT_GRANTED: "replyErrNotGranted",
  UNSUPPORTED: "replyErrUnsupported",
  PERMISSION_DENIED: "replyErrNoApprove",
  PERMISSION_MODE_NOT_ALLOWED: "replyErrPermissionModeNotAllowed",
  NEW_SESSION_NOT_ALLOWED: "replyErrNewSessionNotAllowed",
  DEVICE_NOT_ALLOWED: "replyErrDeviceNotAllowed",
  TOO_MANY_RUNNING: "replyErrTooManyRunning",
  BAD_TEXT: "replyErrBadText",
  NEEDS_IDE_EXTENSION: "replyReasonExtensionTitle",
  NO_CONTROL_CHANNEL: "replyReasonChannelTitle",
  DESKTOP_TOO_OLD: "replyReasonOldDesktopTitle",
};

export function replyErrorKey(code: string | undefined): TextKey | null {
  return (code && REPLY_ERRORS[code]) || null;
}

export function replyNotice(caps: { canSendPrompt?: boolean; bringsToFront?: boolean; needsDesktopControl?: boolean } | null): TextKey | null {
  if (caps?.needsDesktopControl === true) return "sessionNeedsDesktopControl";
  if (caps?.canSendPrompt === true && caps.bringsToFront === true) return "sessionBringsToFront";
  return null;
}
