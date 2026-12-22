import type { Context } from "@fuyu/plugin-base";
import { messagesV1, remindersV1 } from "@fuyu/plugin-services";
import { NOTICE_ACTIONS } from "./text.ts";

export type AlarmNotice = { id: string; title: string; body: string; at: number; actions?: string[] };

export function alarmList(entries: { label: string; time: string }[], zh: boolean): string {
  return entries.map((entry) => `${entry.time}${entry.label ? ` ${entry.label}` : ""}`).join(zh ? "、" : ", ");
}

export function createNotices(ctx: Context, plugin: string, handlers: { snooze(): void; dismiss(): void }) {
  const messages = ctx.services.get(messagesV1);
  const reminders = ctx.services.get(remindersV1);

  messages.on("action", ({ pluginId, action }) => {
    if (pluginId !== plugin) return;
    if (NOTICE_ACTIONS.snooze.some((label) => action.toLowerCase().startsWith(label))) handlers.snooze();
    else if (NOTICE_ACTIONS.dismiss.includes(action)) handlers.dismiss();
  });

  return async function announce({ id, title, body, at, actions = [] }: AlarmNotice) {
    const shown = await messages.notify({ source: plugin, pluginId: plugin, title, body, durationMs: 12_000, actions }).then(
      (answer) => answer?.shown === true,
      () => false,
    );
    if (shown) return;
    await reminders
      .push({ id: `alarm-${id}-${at}`, source: plugin, icon: "bell", title, detail: body, snoozable: actions.length > 0 })
      .catch(() => {});
  };
}
