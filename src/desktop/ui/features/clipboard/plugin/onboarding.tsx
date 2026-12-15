import { useCallback, useMemo } from "react";
import { registerOnboardingClipboardHook, type OnboardingClipboardState } from "../../plugin-kernel/onboardingRegistry";
import { listenClipboardPopupOpened } from "../api";
import { openShortcutLabel } from "../shortcut";
import { useClipboardSettings } from "../useClipboardSettings";

function useClipboardOnboarding(): OnboardingClipboardState {
  const [clipboard, updateClipboard] = useClipboardSettings();
  const setEnabled = useCallback((enabled: boolean) => {
    void updateClipboard({ ...clipboard, enabled });
  }, [clipboard, updateClipboard]);
  const setWinV = useCallback((winV: boolean) => {
    void updateClipboard({ ...clipboard, winV });
  }, [clipboard, updateClipboard]);
  const openKeys = useMemo(() => openShortcutLabel(clipboard), [clipboard]);
  return useMemo(() => ({
    enabled: clipboard.enabled,
    winV: clipboard.winV,
    openKeys,
    setEnabled,
    setWinV,
    listenOpened: listenClipboardPopupOpened,
  }), [clipboard.enabled, clipboard.winV, openKeys, setEnabled, setWinV]);
}

registerOnboardingClipboardHook(useClipboardOnboarding);
