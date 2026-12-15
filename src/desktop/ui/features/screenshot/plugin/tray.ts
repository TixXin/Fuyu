import { DELAY_SECONDS } from "../settings";
import { loadScreenshotSettings } from "../storage";
import { registerTrayScreenshotDelays, registerTrayShortcutProvider } from "../../plugin-kernel/trayRegistry";

registerTrayShortcutProvider("screenshot", {
  readSync: () => loadScreenshotSettings().shortcuts.region || null,
});

registerTrayScreenshotDelays(DELAY_SECONDS);
