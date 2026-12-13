import { isMacOS } from "../platform.ts";

const MAC_SYMBOLS: Readonly<Record<string, string>> = { Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Win: "⌘" };
const MAC_ORDER = ["Ctrl", "Alt", "Shift", "Win"];

export const PRIMARY_KEY = isMacOS ? "⌘" : "Ctrl";

export function isPrimaryKey(event: { ctrlKey: boolean; metaKey: boolean }, mac = isMacOS) {
  return event.ctrlKey || (mac && event.metaKey);
}

export function shortcutLabel(shortcut: string, mac = isMacOS) {
  if (!mac) return shortcut;
  const parts = shortcut.split("+").filter(Boolean);
  const key = parts.filter((part) => !(part in MAC_SYMBOLS)).join("+");
  const modifiers = MAC_ORDER.filter((name) => parts.includes(name)).map((name) => MAC_SYMBOLS[name]);
  return modifiers.join("") + key;
}

export function keyText(text: string, mac = isMacOS) {
  if (!mac) return text;
  return text.replace(/(?:(?:Ctrl|Alt|Shift|Win)\+)+/g, (combo) => {
    const names = combo.split("+").filter(Boolean);
    if (names.length === 1 && names[0] === "Ctrl") return "⌘";
    return MAC_ORDER.filter((name) => names.includes(name)).map((name) => MAC_SYMBOLS[name]).join("");
  });
}

export type ShortcutKeyboardEvent = Pick<
  KeyboardEvent,
  "altKey" | "ctrlKey" | "key" | "metaKey" | "shiftKey"
> & { code?: string };

const STANDALONE_SHORTCUT_KEYS = new Set(["PrintScreen", "Pause"]);
const FUNCTION_KEY_PATTERN = /^F(?:[1-9]|1[0-9]|2[0-4])$/;

export function isStandaloneShortcutKey(label: string) {
  return FUNCTION_KEY_PATTERN.test(label) || STANDALONE_SHORTCUT_KEYS.has(label);
}

function keyFromCode(code: string | undefined) {
  if (!code) return null;
  const match = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(code);
  if (match) return match[1] ?? match[2];
  if (FUNCTION_KEY_PATTERN.test(code) || STANDALONE_SHORTCUT_KEYS.has(code)) return code;
  return null;
}

export const MODIFIER_KEY_NAMES = new Set([
  "Alt",
  "AltGraph",
  "Control",
  "Meta",
  "Shift",
]);

export function normalizeShortcutKeyLabel(key: string) {
  if (key === " " || key === "Spacebar") {
    return "Space";
  }

  if (key.length === 1) {
    return key.toUpperCase();
  }

  const upper = key.trim().toUpperCase();
  if (FUNCTION_KEY_PATTERN.test(upper)) {
    return upper;
  }

  switch (upper) {
    case "ESCAPE":
    case "ESC":
      return "Esc";
    case "ARROWUP":
    case "UP":
      return "Up";
    case "ARROWDOWN":
    case "DOWN":
      return "Down";
    case "ARROWLEFT":
    case "LEFT":
      return "Left";
    case "ARROWRIGHT":
    case "RIGHT":
      return "Right";
    case "PRINTSCREEN":
    case "PRINT SCREEN":
    case "PRTSC":
    case "PRTSCR":
    case "SNAPSHOT":
      return "PrintScreen";
    case "PAUSE":
    case "PAUSEBREAK":
      return "Pause";
    default:
      return key;
  }
}

export function buildShortcutFromEvent(event: ShortcutKeyboardEvent) {
  if (MODIFIER_KEY_NAMES.has(event.key)) {
    return null;
  }

  const parts: string[] = [];

  if (event.ctrlKey) {
    parts.push("Ctrl");
  }

  if (event.altKey) {
    parts.push("Alt");
  }

  if (event.shiftKey) {
    parts.push("Shift");
  }

  if (event.metaKey) {
    parts.push("Win");
  }

  const keyLabel = keyFromCode(event.code) ?? normalizeShortcutKeyLabel(event.key);

  if (parts.length === 0 && !isStandaloneShortcutKey(keyLabel)) {
    return null;
  }

  parts.push(keyLabel);
  return parts.join("+");
}

export function isEditableTarget(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) {
    return false;
  }

  return (
    target.isContentEditable ||
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement
  );
}
