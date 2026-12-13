import { useCallback, useEffect, useState } from "react";
import { listenDesktopFormsChanged, readDesktopForms, requestNotificationAccess, saveIslandEnabled } from "./api";

export function useDesktopForms() {
  const [island, setIsland] = useState(true);
  const [notificationsAllowed, setNotificationsAllowed] = useState(true);
  const [failed, setFailed] = useState(false);

  const refresh = useCallback(async () => {
    const forms = await readDesktopForms();
    if (!forms) return;
    setIsland(forms.island);
    setNotificationsAllowed(forms.notificationsAllowed);
  }, []);

  useEffect(() => {
    let live = true;
    let stop: (() => void) | undefined;
    const reload = () => {
      refresh().catch((error: unknown) => console.error("Failed to read what shows on the desktop", error));
    };
    reload();
    window.addEventListener("focus", reload);
    void listenDesktopFormsChanged((next) => {
      if (live) setIsland(next);
    })
      .then((unlisten) => {
        if (live) stop = unlisten;
        else unlisten();
      })
      .catch((error: unknown) => console.error("Failed to listen for what shows on the desktop", error));
    return () => {
      live = false;
      window.removeEventListener("focus", reload);
      stop?.();
    };
  }, [refresh]);

  const switchIsland = useCallback(async (next: boolean) => {
    setIsland(next);
    setFailed(false);
    try {
      await saveIslandEnabled(next);
    } catch (error) {
      console.error("Failed to switch the island", error);
      setFailed(true);
      await refresh().catch(() => setIsland(!next));
    }
  }, [refresh]);

  const allowNotifications = useCallback(async () => {
    try {
      setNotificationsAllowed(await requestNotificationAccess());
    } catch (error) {
      console.error("Failed to ask for notification access", error);
    }
  }, []);

  return { island, notificationsAllowed, failed, switchIsland, allowNotifications };
}
