import type { Context } from "@fuyu/plugin-base";
import { clipboardV1 } from "@fuyu/plugin-services";
import { joinLinesAction, type ClipboardActionsApi } from "./joinLines.ts";

export const name = "{{name}}";

export function apply(ctx: Context) {
  const clipboard = ctx.services.get(clipboardV1);
  ctx.inject(["clipboard.actions"], (inner) => {
    const actions = (inner as unknown as { clipboardActions?: ClipboardActionsApi }).clipboardActions;
    actions?.register(joinLinesAction((text) => clipboard.copyText({ text })));
  });
}
