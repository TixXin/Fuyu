import { getClipboardHistory } from "../api";
import { registerTrayShortcutProvider } from "../../plugin-kernel/trayRegistry";

const CLIPBOARD_RECHECK_MS = 5 * 60 * 1000;

registerTrayShortcutProvider("clipboard", {
  cacheMs: CLIPBOARD_RECHECK_MS,
  readAsync: async () => {
    const { settings } = await getClipboardHistory();
    return settings.shortcutEnabled ? settings.shortcut || null : null;
  },
});
