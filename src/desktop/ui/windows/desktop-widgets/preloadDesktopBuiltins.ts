import { loadDesktopWidgetsSettings } from "../../features/desktop-widgets/storage";
import { ensureDesktopBuiltins } from "../island/slots/desktopBuiltins";

export function preloadDesktopBuiltins(): Promise<void> {
  const widgetIds = loadDesktopWidgetsSettings().widgets.map((item) => item.widgetId ?? item.id);
  return ensureDesktopBuiltins(widgetIds);
}
