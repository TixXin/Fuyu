export class KeyBindingError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "KeyBindingError";
    this.code = code;
  }
}

const MODIFIERS = Object.freeze({
  mod: "mod",
  cmdorctrl: "mod",
  commandorcontrol: "mod",
  ctrl: "ctrl",
  control: "ctrl",
  alt: "alt",
  option: "alt",
  opt: "alt",
  shift: "shift",
  meta: "meta",
  cmd: "meta",
  command: "meta",
  super: "meta",
  win: "meta",
});

const NAMED_KEYS = Object.freeze({
  escape: "Escape",
  esc: "Escape",
  enter: "Enter",
  return: "Enter",
  tab: "Tab",
  space: "Space",
  spacebar: "Space",
  backspace: "Backspace",
  delete: "Delete",
  del: "Delete",
  insert: "Insert",
  home: "Home",
  end: "End",
  pageup: "PageUp",
  pagedown: "PageDown",
  arrowup: "ArrowUp",
  up: "ArrowUp",
  arrowdown: "ArrowDown",
  down: "ArrowDown",
  arrowleft: "ArrowLeft",
  left: "ArrowLeft",
  arrowright: "ArrowRight",
  right: "ArrowRight",
  comma: ",",
  period: ".",
  dot: ".",
  slash: "/",
  semicolon: ";",
  quote: "'",
  bracketleft: "[",
  bracketright: "]",
  backslash: "\\",
  minus: "-",
  equal: "=",
  equals: "=",
  backquote: "`",
});

const CODE_KEYS = Object.freeze({
  Comma: ",",
  Period: ".",
  Slash: "/",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Minus: "-",
  Equal: "=",
  Backquote: "`",
  Space: "Space",
});

export const RESERVED_KEYS = Object.freeze(["Escape", "Tab", "Shift+Tab", "Mod+,", "Ctrl+Tab", "Ctrl+Shift+Tab", ...Array.from({ length: 10 }, (_, digit) => `Alt+${digit}`)]);

function normalizeKey(raw) {
  const lower = raw.toLowerCase();
  if (Object.hasOwn(NAMED_KEYS, lower)) return NAMED_KEYS[lower];
  if (/^f(?:[1-9]|1\d|2[0-4])$/.test(lower)) return raw.toUpperCase();
  if ([...raw].length !== 1 || /\s/.test(raw)) return null;
  return /^[a-z]$/i.test(raw) ? raw.toUpperCase() : raw;
}

export function parseKeyCombo(combo) {
  if (typeof combo !== "string") return null;
  const text = combo.trim();
  if (!text) return null;
  let parts = text.split("+").map((part) => part.trim());
  let keyText;
  if (text.endsWith("+")) {
    keyText = "+";
    parts = parts.slice(0, -2);
  } else {
    keyText = parts.pop();
  }
  const key = keyText ? normalizeKey(keyText) : null;
  if (!key) return null;
  const parsed = { key, mod: false, ctrl: false, alt: false, shift: false, meta: false };
  for (const part of parts) {
    const modifier = MODIFIERS[part.toLowerCase()];
    if (!modifier || parsed[modifier]) return null;
    parsed[modifier] = true;
  }
  return parsed;
}

function resolved(parsed, mac) {
  return {
    ctrl: parsed.ctrl || (parsed.mod && !mac),
    meta: parsed.meta || (parsed.mod && mac),
    alt: parsed.alt,
    shift: parsed.shift,
    key: parsed.key,
  };
}

const sameKeys = (left, right) => left.ctrl === right.ctrl && left.meta === right.meta && left.alt === right.alt && left.shift === right.shift && left.key === right.key;

const RESERVED_PARSED = RESERVED_KEYS.map((combo) => parseKeyCombo(combo));

export function isReservedCombo(parsed) {
  if (!parsed) return false;
  return [true, false].some((mac) => RESERVED_PARSED.some((reserved) => sameKeys(resolved(parsed, mac), resolved(reserved, mac))));
}

export function keyOfEvent(event) {
  const code = typeof event?.code === "string" ? event.code : "";
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1];
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(code);
  if (digit) return digit[1];
  if (Object.hasOwn(CODE_KEYS, code)) return CODE_KEYS[code];
  const key = typeof event?.key === "string" ? event.key : "";
  if (key === " ") return "Space";
  if (key === "Esc") return "Escape";
  return key.length === 1 && /[a-z]/.test(key) ? key.toUpperCase() : key;
}

export function matchesKeyCombo(parsed, event, mac) {
  if (!parsed || !event) return false;
  const want = resolved(parsed, mac);
  const got = { ctrl: Boolean(event.ctrlKey), meta: Boolean(event.metaKey), alt: Boolean(event.altKey), shift: Boolean(event.shiftKey), key: keyOfEvent(event) };
  return sameKeys(want, got);
}
