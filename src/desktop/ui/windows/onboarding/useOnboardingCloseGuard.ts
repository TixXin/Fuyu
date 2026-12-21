import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { settingsWindowOpening } from "../settings/api";
import type { MarketFocusTarget, SettingsFocusSection } from "../settings/storage";
import { requestIslandWelcome, sendIslandDirectorCommand } from "./storage";
import { closeOnboardingGuide } from "./useOnboardingShell";

export type PendingCloseAction =
  | { kind: "close" }
  | { kind: "finish" }
  | { kind: "settings"; section?: SettingsFocusSection; market?: MarketFocusTarget };

export function useOnboardingCloseGuard({
  activeWhatsNew,
  installActive,
  restoreAnchor,
  cancelQueue,
}: {
  activeWhatsNew: boolean;
  installActive: boolean;
  restoreAnchor: () => void;
  cancelQueue: () => void;
}) {
  const [pendingClose, setPendingClose] = useState<PendingCloseAction | null>(null);
  const closingConfirmedRef = useRef(false);
  const restoredRef = useRef(false);
  const activeInstallRef = useRef(false);
  const restoreAnchorRef = useRef(restoreAnchor);
  activeInstallRef.current = installActive;
  restoreAnchorRef.current = restoreAnchor;

  useEffect(() => {
    if (!installActive && pendingClose) setPendingClose(null);
  }, [installActive, pendingClose]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    const current = getCurrentWindow();
    if (typeof current.onCloseRequested !== "function") return;
    void current
      .onCloseRequested((event) => {
        if (!closingConfirmedRef.current) {
          if (activeInstallRef.current) {
            event.preventDefault();
            setPendingClose({ kind: "close" });
            return;
          }
          if (!restoredRef.current) {
            restoredRef.current = true;
            restoreAnchorRef.current();
            sendIslandDirectorCommand({ action: "collapse" });
          }
        }
      })
      .then((off) => {
        if (active) unlisten = off;
        else off();
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const performCloseGuide = useCallback(() => {
    closingConfirmedRef.current = true;
    if (!restoredRef.current) {
      restoredRef.current = true;
      restoreAnchor();
    }
    closeOnboardingGuide();
  }, [restoreAnchor]);

  const performFinish = useCallback(() => {
    if (!activeWhatsNew) requestIslandWelcome("ready");
    performCloseGuide();
  }, [activeWhatsNew, performCloseGuide]);

  const execute = useCallback((action: PendingCloseAction) => {
    if (action.kind === "close") {
      performCloseGuide();
    } else if (action.kind === "finish") {
      performFinish();
    } else {
      void settingsWindowOpening(action.section, action.market?.bundle, action.market).then(performFinish);
    }
  }, [performCloseGuide, performFinish]);

  const requestClose = useCallback((action: PendingCloseAction) => {
    if (installActive) {
      setPendingClose(action);
      return;
    }
    execute(action);
  }, [execute, installActive]);

  const closeGuide = useCallback(() => requestClose({ kind: "close" }), [requestClose]);
  const finish = useCallback(() => requestClose({ kind: "finish" }), [requestClose]);
  const leaveForSettings = useCallback(
    (section?: SettingsFocusSection, market?: MarketFocusTarget) => requestClose({ kind: "settings", section, market }),
    [requestClose],
  );

  const dismissPendingClose = useCallback(() => setPendingClose(null), []);

  const confirmCancelAndClose = useCallback(() => {
    const action = pendingClose ?? { kind: "close" };
    setPendingClose(null);
    cancelQueue();
    execute(action);
  }, [cancelQueue, execute, pendingClose]);

  return {
    pendingClose,
    closeGuide,
    finish,
    leaveForSettings,
    dismissPendingClose,
    confirmCancelAndClose,
  };
}
