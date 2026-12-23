import { useCallback, useEffect, useState } from "react";
import type { ActionScheduleEntry, ActionScheduleInput } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { actionsClient } from "./useActionList.ts";

export type ActionSchedulesState = {
  schedules: ActionScheduleEntry[];
  failure: unknown;
  busy: boolean;
  runningId: string | null;
  save: (schedule: ActionScheduleInput) => Promise<boolean>;
  remove: (id: string) => Promise<boolean>;
  toggle: (entry: ActionScheduleEntry, enabled: boolean) => Promise<ActionScheduleEntry | null>;
  runNow: (id: string) => Promise<void>;
};

export function useActionSchedules(): ActionSchedulesState {
  const [schedules, setSchedules] = useState<ActionScheduleEntry[]>([]);
  const [failure, setFailure] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [runningId, setRunningId] = useState<string | null>(null);

  const refresh = useCallback(() => {
    actionsClient
      .listSchedules()
      .then((answer) => {
        setSchedules(answer.schedules);
        setFailure(null);
      })
      .catch((error: unknown) => setFailure(error));
  }, []);

  useEffect(() => {
    refresh();
    const offChanged = actionsClient.on("changed", refresh);
    const offWatch = windowServices.watch(refresh);
    return () => {
      void offChanged();
      offWatch();
    };
  }, [refresh]);

  const save = useCallback(async (schedule: ActionScheduleInput) => {
    setBusy(true);
    setFailure(null);
    try {
      await actionsClient.saveSchedule({ schedule });
      refresh();
      return true;
    } catch (error: unknown) {
      setFailure(error);
      return false;
    } finally {
      setBusy(false);
    }
  }, [refresh]);

  const remove = useCallback(async (id: string) => {
    setBusy(true);
    setFailure(null);
    try {
      await actionsClient.removeSchedule({ id });
      refresh();
      return true;
    } catch (error: unknown) {
      setFailure(error);
      return false;
    } finally {
      setBusy(false);
    }
  }, [refresh]);

  const toggle = useCallback(async (entry: ActionScheduleEntry, enabled: boolean) => {
    setFailure(null);
    try {
      const saved = await actionsClient.saveSchedule({
        schedule: {
          id: entry.id,
          actionId: entry.actionId,
          enabled,
          trigger: entry.trigger,
          catchUpMissed: entry.catchUpMissed,
          notifyOnFailure: entry.notifyOnFailure,
          ...(entry.input ? { input: entry.input } : {}),
        },
      });
      refresh();
      return saved;
    } catch (error: unknown) {
      setFailure(error);
      return null;
    }
  }, [refresh]);

  const runNow = useCallback(async (id: string) => {
    setRunningId(id);
    setFailure(null);
    try {
      await actionsClient.runSchedule({ id });
      refresh();
    } catch (error: unknown) {
      setFailure(error);
    } finally {
      setRunningId((current) => (current === id ? null : current));
    }
  }, [refresh]);

  return { schedules, failure, busy, runningId, save, remove, toggle, runNow };
}
