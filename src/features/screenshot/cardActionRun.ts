import type { ScreenshotActionContext, ScreenshotActionItem, ScreenshotActionResult } from "./host/actions.mjs";

export type CardAction = ScreenshotActionItem & { where: "window" | "host"; readsText?: boolean };

export type CardActionDeps = {
  keepScreenshot: (path: string) => Promise<string>;
  readKeptScreenshotText: (path: string) => Promise<string | null>;
  runWindow: (id: string, context: ScreenshotActionContext) => Promise<ScreenshotActionResult>;
  runHost: (id: string, context: ScreenshotActionContext) => Promise<{ message?: unknown; dismiss?: unknown } | null | undefined>;
};

export function shouldReadActionText(
  action: Pick<CardAction, "id" | "readsText">,
  context: Pick<ScreenshotActionContext, "text">,
): boolean {
  if (typeof context.text === "string" && context.text.trim().length > 0) return false;
  return action.id === "todos.todo" || action.readsText === true;
}

export async function executeCardAction(
  action: CardAction,
  context: ScreenshotActionContext,
  deps: CardActionDeps,
): Promise<ScreenshotActionResult> {
  const path = action.keeps ? await deps.keepScreenshot(context.path) : context.path;
  const recognized = shouldReadActionText(action, context)
    ? (await deps.readKeptScreenshotText(path).catch(() => null))?.trim() ?? ""
    : "";
  const ready: ScreenshotActionContext = { ...context, path, ...(recognized ? { text: recognized } : {}) };
  if (action.where === "window") return deps.runWindow(action.id, ready);
  const answer = await deps.runHost(action.id, ready);
  return { message: typeof answer?.message === "string" ? answer.message : null, dismiss: answer?.dismiss === true };
}
