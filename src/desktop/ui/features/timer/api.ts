import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Presence } from "./breakReminders";
import type { IslandReminders, QueuedReminder, ReminderAction } from "./reminderQueue";
import { listenIslandEntry } from "../../lib/island-entry/api.ts";

export const ISLAND_REMINDERS_CHANGED_EVENT = "island-reminders-changed";
export const ISLAND_REMINDER_ACTION_EVENT = "island-reminder-action";
export const TIMER_SHORTCUT_EVENT = "timer-shortcut";
export const TIMER_SHORTCUT_STATUS_EVENT = "timer-shortcut-status";

export type TimerShortcutProblem = "invalid" | "taken";

export async function readPresence(): Promise<Presence> {
  const [idleSeconds, locked] = await Promise.all([
    invoke<number | null>("get_user_idle_seconds"),
    invoke<boolean>("is_session_locked"),
  ]);
  return { idleSeconds, locked };
}

export function getIslandReminders(): Promise<IslandReminders | null> {
  return invoke<IslandReminders | null>("get_island_reminders");
}

export function pushReminder(reminder: QueuedReminder): Promise<void> {
  return invoke<void>("push_island_reminder", { reminder });
}

export function replaceReminders(source: string, reminders: readonly QueuedReminder[]): Promise<void> {
  return invoke<void>("replace_island_reminders", { source, reminders });
}

export function actOnIslandReminder(id: string, action: ReminderAction): Promise<boolean> {
  return invoke<boolean>("act_on_island_reminder", { id, action });
}

export function listenIslandReminders(handler: (reminders: IslandReminders) => void): Promise<UnlistenFn> {
  return listen<IslandReminders>(ISLAND_REMINDERS_CHANGED_EVENT, ({ payload }) => handler(payload));
}

export function listenIslandReminderAction(handler: (done: { id: string; action: ReminderAction }) => void): Promise<UnlistenFn> {
  return listen<{ id: string; action: ReminderAction }>(ISLAND_REMINDER_ACTION_EVENT, ({ payload }) => handler(payload));
}

export function listenTimerShortcut(handler: () => void): Promise<UnlistenFn> {
  return listenIslandEntry(TIMER_SHORTCUT_EVENT, () => handler());
}

export function getTimerShortcutProblem(): Promise<TimerShortcutProblem | null> {
  return invoke<TimerShortcutProblem | null>("get_timer_shortcut_problem");
}

export function listenTimerShortcutProblem(handler: (problem: TimerShortcutProblem | null) => void): Promise<UnlistenFn> {
  return listen<TimerShortcutProblem | null>(TIMER_SHORTCUT_STATUS_EVENT, ({ payload }) => handler(payload));
}
