import { useSyncExternalStore } from "react";
import {
  actOnIslandReminder as act,
  getIslandReminders,
  listenIslandReminderAction,
  listenIslandReminders,
  pushReminder,
  replaceReminders,
} from "./api.ts";
import { createReminderHandlers, NO_REMINDERS, queuedReminder, type IslandReminder, type IslandReminders, type ReminderAction } from "./reminderQueue.ts";

export type { IslandReminder, ReminderIcon } from "./reminderQueue.ts";

let shown = NO_REMINDERS;
let connected = false;
const listeners = new Set<() => void>();
const handlers = createReminderHandlers();

const logFailure = (error: unknown) => console.error("Failed to reach the reminder queue", error);

function show(next: IslandReminders) {
  shown = next;
  listeners.forEach((listener) => listener());
}

function connect() {
  if (connected || new URLSearchParams(window.location.search).get("window") !== null) return;
  connected = true;
  let heard = false;
  const load = () => getIslandReminders();
  void Promise.all([
    listenIslandReminders((next) => {
      heard = true;
      show(next);
    }),
    listenIslandReminderAction(({ id, action }) => handlers.run(id, action)),
  ])
    .then(load)
    .then((next) => {
      if (next && !heard) show(next);
    })
    .catch(logFailure);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) void load().then((next) => next && show(next)).catch(logFailure);
  });
}

export async function pushIslandReminder(reminder: IslandReminder): Promise<void> {
  connect();
  handlers.keep(reminder);
  await pushReminder(queuedReminder(reminder));
}

export function replaceIslandReminders(source: string, reminders: readonly IslandReminder[]) {
  connect();
  handlers.dropSource(source, reminders);
  reminders.forEach((reminder) => handlers.keep(reminder));
  void replaceReminders(source, reminders.map(queuedReminder)).catch(logFailure);
}

export function actOnIslandReminder(id: string, action: ReminderAction) {
  void act(id, action).catch(logFailure);
}

export function canCompleteReminder(id: string): boolean {
  return handlers.completes(id);
}

function subscribe(listener: () => void) {
  connect();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useIslandReminders(): IslandReminders {
  return useSyncExternalStore(subscribe, () => shown);
}
