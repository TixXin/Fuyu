import { useFocusEffect } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { pushController } from "../../push/index.ts";
import { isSessionMutedInPrefs } from "../../push/prefs.ts";
import { usePushState } from "../../push/usePushState.ts";

export function useSessionPushState({
  desktopId,
  provider,
  sessionId,
  demo,
}: {
  desktopId: string | null;
  provider: string;
  sessionId: string;
  demo: boolean;
}) {
  const pushState = usePushState();
  const [demoMuted, setDemoMuted] = useState(false);

  useEffect(() => {
    setDemoMuted(false);
  }, [desktopId, provider, sessionId, demo]);

  useFocusEffect(
    useCallback(() => {
      if (demo || !desktopId || !provider || !sessionId) return undefined;
      const target = { desktopId, provider, sessionId };
      pushController.setViewing(target);
      return () => {
        pushController.clearViewing(target);
      };
    }, [demo, desktopId, provider, sessionId]),
  );

  const muted = demo ? demoMuted : isSessionMutedInPrefs(pushState.prefs, desktopId, provider, sessionId);

  const toggleMute = useCallback((): boolean => {
    const next = !muted;
    if (demo) {
      setDemoMuted(next);
      return next;
    }
    if (desktopId && provider && sessionId) {
      void pushController.setSessionMuted(desktopId, { provider, sessionId }, next);
    }
    return next;
  }, [demo, desktopId, muted, provider, sessionId]);

  return { muted, toggleMute };
}
