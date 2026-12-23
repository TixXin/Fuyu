import { textActionsV1 } from "@fuyu/plugin-services";

export const name = "text-actions";
export const inject = { commands: null };

export const OPEN_COMMAND = "open";
export const OPEN_KEYBINDING = "Alt+Shift+S";
export const MAX_TEXT = 20_000;
const OPEN_TITLE = Object.freeze({ "zh-CN": "划词动作条", en: "Actions for selected text" });
const SURFACE = "selection";

function textActionError(code, message) {
  return Object.assign(new Error(message), { code });
}

export function textOf(params, method) {
  const text = params?.text;
  if (method === "open" && (text === undefined || text === null)) return "";
  if (typeof text !== "string") throw textActionError("bad-params", `text-actions/v1.${method}: text must be a string`);
  return text.slice(0, MAX_TEXT);
}

function localeOf(params) {
  return params?.locale === "en" ? "en" : "zh";
}

function labelOf(label, locale) {
  if (typeof label === "function") return String(label(locale) ?? "");
  if (typeof label === "string") return label;
  if (label && typeof label === "object") return String(label[locale] ?? label.zh ?? label.en ?? "");
  return "";
}

export function selectionItem(text) {
  const now = Date.now();
  return { id: "selection", kind: "text", hash: "", createdAt: now, copiedAt: now, preview: text.slice(0, 200), text };
}

export function resultOf(value) {
  const text = typeof value === "string" ? value : typeof value?.text === "string" ? value.text : null;
  return { text: text === null || text.trim() === "" ? null : text.slice(0, MAX_TEXT) };
}

export function apply(ctx) {
  let registry = null;
  ctx.inject(["clipboard.actions"], (inner) => {
    const actions = inner.clipboardActions;
    registry = actions;
    inner.effect(() => () => {
      if (registry === actions) registry = null;
    }, "textActions.clipboardActions");
  });

  const matching = (text) => (registry ? registry.forItem(selectionItem(text), SURFACE) : []);

  let provider = null;
  provider = ctx.services.provide(textActionsV1, {
    open: (params) => {
      provider?.emit("open", { text: textOf(params, "open") });
      return { opened: true };
    },
    actions: (params) => {
      const text = textOf(params, "actions");
      const locale = localeOf(params);
      return {
        actions: matching(text).map((spec) => ({
          id: spec.id,
          label: labelOf(spec.label, locale),
          note: spec.note === undefined ? null : labelOf(spec.note, locale) || null,
          icon: spec.icon,
        })),
      };
    },
    run: async (params) => {
      const text = textOf(params, "run");
      const id = params?.id;
      if (typeof id !== "string" || id === "") throw textActionError("bad-params", "text-actions/v1.run needs the action id");
      const current = registry;
      if (!current || !matching(text).some((spec) => spec.id === id)) throw textActionError("not-found", `text action ${id} is not registered for this text`);
      try {
        return resultOf(await current.run(id, { item: selectionItem(text), locale: localeOf(params), surface: SURFACE }));
      } catch (error) {
        throw textActionError("failed", error instanceof Error ? error.message : String(error));
      }
    },
  });

  ctx.commands.register(OPEN_COMMAND, (args) => void provider?.emit("open", { text: textOf(args ?? {}, "open"), ...(args?.unsaved === true && { unsaved: true }) }), { title: OPEN_TITLE, keybinding: OPEN_KEYBINDING });
}
