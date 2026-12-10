import { useCallback, useEffect, useMemo, useState } from "react";
import { isPluginNoticeMuted, rememberNoticeSender } from "../../../lib/plugin-notice-mutes/storage.ts";
import { getLocalApiActivities, listenLocalApiActivities, pressLocalApiActivity } from "../api";
import { normalizeActivities, pressKey, type LocalApiActivity } from "./activityModel.ts";

export type LocalApiActivities = {
  activities: readonly LocalApiActivity[];
  pressed: ReadonlySet<string>;
  failed: ReadonlySet<string>;
  press: (activity: LocalApiActivity, button: string) => void;
};

function keep(current: ReadonlySet<string>, keys: ReadonlySet<string>): ReadonlySet<string> {
  return [...current].every((key) => keys.has(key)) ? current : new Set([...current].filter((key) => keys.has(key)));
}

export function useLocalApiActivities(): LocalApiActivities {
  const [all, setAll] = useState<LocalApiActivity[]>([]);
  const [pressed, setPressed] = useState<ReadonlySet<string>>(() => new Set());
  const [failed, setFailed] = useState<ReadonlySet<string>>(() => new Set());

  const apply = useCallback((payload: unknown) => {
    const next = normalizeActivities(payload);
    const keys = new Set(next.map(pressKey));
    setAll(next);
    setPressed((current) => keep(current, keys));
    setFailed((current) => keep(current, keys));
  }, []);

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenLocalApiActivities(apply)
      .then((next) => {
        if (didCancel) next();
        else unlisten = next;
      })
      .catch((error) => console.error("Failed to listen for local API activities", error));
    void getLocalApiActivities()
      .then((payload) => {
        if (!didCancel) apply(payload);
      })
      .catch((error) => console.error("Failed to read local API activities", error));
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, [apply]);

  useEffect(() => {
    for (const sender of new Set(all.map((item) => item.sender))) rememberNoticeSender(sender);
  }, [all]);

  const activities = useMemo(() => all.filter((item) => !isPluginNoticeMuted(item.sender)), [all]);

  const press = useCallback((activity: LocalApiActivity, button: string) => {
    const key = pressKey(activity);
    setPressed((current) => new Set(current).add(key));
    void pressLocalApiActivity(activity.sender, activity.id, button).catch(() => setFailed((current) => new Set(current).add(key)));
  }, []);

  return { activities, pressed, failed, press };
}
