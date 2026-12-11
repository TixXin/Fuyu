import type { Context } from "@fuyu/plugin-base";
import { messagesV1, windowsManageV1 } from "@fuyu/plugin-services";
import { bindLocale, currentLocale } from "./locale.ts";
import { COMMANDS, KEYBINDINGS, planSnap, type SnapCommand } from "./model.ts";
import { commandTitle, TEXT, type NoticeKey } from "./text.ts";

export const name = "@fuyu/window-snap";
export const inject = {
  commands: null,
  "messages/v1": null,
  "windows.manage/v1": { required: false },
};

const NOTICE_MS = 4000;
const QUIET_CODES = new Set(["protected", "not-found", "rate-limited"]);

function errorCode(error: unknown): string {
  const code = (error as { code?: unknown } | null)?.code;
  return typeof code === "string" ? code : "failed";
}

function errorMessage(error: unknown): string {
  const message = (error as { message?: unknown } | null)?.message;
  return typeof message === "string" ? message : String(error);
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const windows = ctx.services.get(windowsManageV1);
  const messages = ctx.services.get(messagesV1);

  const notify = (key: NoticeKey, detail = "") => {
    const text = TEXT[currentLocale()];
    void Promise.resolve(
      messages.notify({ source: name, pluginId: name, title: text.title, body: `${text.notices[key]}${detail}`, durationMs: NOTICE_MS, layout: "inline" }),
    ).catch(() => undefined);
  };

  const report = (error: unknown) => {
    const code = errorCode(error);
    if (code === "permission-denied") return notify("needGrant");
    if (code === "not-ready") return notify("needAccessibility");
    if (QUIET_CODES.has(code)) return;
    notify("failed", errorMessage(error));
  };

  async function run(command: SnapCommand) {
    try {
      const plan = planSnap(await windows.list({}), command);
      if (plan === "no-window") return notify("noWindow");
      if (plan === "one-display") return notify("oneDisplay");
      await windows.snap(plan);
    } catch (error) {
      report(error);
    }
  }

  for (const command of COMMANDS) {
    ctx.commands.register(command, () => run(command), { title: commandTitle(command), keybinding: KEYBINDINGS[command] });
  }
}
