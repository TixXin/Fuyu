import type { CommandActionResult, Context } from "@fuyu/plugin-base";
import { ACTIONS, COMMAND, MESSAGES, SAMPLES, TITLE, addForm, detailView, listView, snippetFrom, type Snippet } from "./snippets.ts";

export const name = "{{name}}";
export const inject = ["commands"];

export function apply(ctx: Context) {
  let snippets: Snippet[] = [...SAMPLES];
  const lists = new Set<string>();

  ctx.commands.register(COMMAND, () => null, { title: TITLE });

  const commands = ctx.commands;
  if (typeof commands.view !== "function" || typeof commands.onAction !== "function") return;

  const refreshLists = () => {
    for (const viewId of lists) {
      void Promise.resolve(commands.update?.(viewId, { replace: listView(snippets) })).then((open) => {
        if (open === false) lists.delete(viewId);
      });
    }
  };

  commands.view(COMMAND, ({ args, viewId }) => {
    const id = typeof args === "object" && args !== null && "id" in args ? args.id : null;
    const snippet = snippets.find((entry) => entry.id === id);
    if (snippet) return detailView(snippet);
    lists.add(viewId);
    return listView(snippets);
  });

  commands.onAction(COMMAND, ({ action, item, values }): CommandActionResult | undefined => {
    if (action === ACTIONS.details && item) return { push: { command: COMMAND, args: { id: item.id } } };
    if (action === ACTIONS.add) return { push: { view: addForm() } };
    if (action === ACTIONS.remove && item) {
      snippets = snippets.filter((snippet) => snippet.id !== item.id);
      return { replace: listView(snippets), message: MESSAGES.removed };
    }
    if (action === ACTIONS.save) {
      const snippet = snippetFrom(values, snippets);
      if (!snippet) return undefined;
      snippets = [snippet, ...snippets];
      refreshLists();
      return { pop: true, message: MESSAGES.saved };
    }
    return undefined;
  });
}
