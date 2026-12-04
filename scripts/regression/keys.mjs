export const KEY_BINDING = "__regressionKeys";
export const KEY_DONE = "__regressionKeysDone";

const NAMED = {
  Tab: ["Tab", 9],
  Enter: ["Enter", 13, "\r"],
  " ": ["Space", 32, " "],
  Escape: ["Escape", 27],
  Backspace: ["Backspace", 8],
  ArrowLeft: ["ArrowLeft", 37],
  ArrowUp: ["ArrowUp", 38],
  ArrowRight: ["ArrowRight", 39],
  ArrowDown: ["ArrowDown", 40],
  Home: ["Home", 36],
  End: ["End", 35],
};
const MODIFIERS = { Alt: 1, Control: 2, Meta: 4, Shift: 8 };

export function keyEvents(combo) {
  const parts = combo.length > 1 ? combo.split("+") : [combo];
  const key = parts.pop();
  let modifiers = 0;
  for (const part of parts) {
    if (!Object.hasOwn(MODIFIERS, part)) throw new Error(`Unknown modifier ${part} in key ${JSON.stringify(combo)}`);
    modifiers |= MODIFIERS[part];
  }
  let code;
  let keyCode;
  let text;
  if (Object.hasOwn(NAMED, key)) [code, keyCode, text] = NAMED[key];
  else if (/^[a-z0-9]$/i.test(key)) {
    code = /\d/.test(key) ? `Digit${key}` : `Key${key.toUpperCase()}`;
    keyCode = key.toUpperCase().charCodeAt(0);
    text = key;
  } else throw new Error(`Unknown key ${JSON.stringify(combo)}`);
  if (modifiers & (MODIFIERS.Alt | MODIFIERS.Control | MODIFIERS.Meta)) text = undefined;
  const shared = { modifiers, key, code, windowsVirtualKeyCode: keyCode, nativeVirtualKeyCode: keyCode };
  const down = text ? { type: "keyDown", ...shared, text, unmodifiedText: text } : { type: "rawKeyDown", ...shared };
  return [down, { type: "keyUp", ...shared }];
}

export async function pressKeys(send, payload) {
  let id = null;
  let error = null;
  try {
    const request = JSON.parse(payload);
    id = request.id;
    const events = request.keys.flatMap(keyEvents);
    for (const event of events) await send("Input.dispatchKeyEvent", event);
  } catch (caught) {
    error = caught instanceof Error ? caught.message : String(caught);
  }
  await send("Runtime.evaluate", { expression: `window.${KEY_DONE}?.(${JSON.stringify(id)}, ${JSON.stringify(error)})` }).catch(() => undefined);
}
