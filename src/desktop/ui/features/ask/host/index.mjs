import { askV1 } from "@fuyu/plugin-services";

export const name = "ask";
export const inject = { commands: null };

export const OPEN_COMMAND = "open";
export const OPEN_KEYBINDING = "Alt+Shift+A";
export const MAX_OPEN_TEXT = 20_000;
const OPEN_TITLE = Object.freeze({ "zh-CN": "快问", en: "Quick ask" });

export function openTextOf(params) {
  const text = params?.text;
  if (text === undefined || text === null) return "";
  if (typeof text !== "string") throw Object.assign(new Error("ask/v1.open: text must be a string"), { code: "bad-params" });
  return text.slice(0, MAX_OPEN_TEXT);
}

export function apply(ctx) {
  let provider = null;
  provider = ctx.services.provide(askV1, {
    open: (params) => {
      provider?.emit("open", { text: openTextOf(params) });
      return { opened: true };
    },
  });
  ctx.commands.register(OPEN_COMMAND, () => void provider?.emit("open", { text: "" }), { title: OPEN_TITLE, keybinding: OPEN_KEYBINDING });
}
