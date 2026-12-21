import { provideCaptureService } from "./captureHost.mjs";
import { provideComputerControlService } from "./computerControlHost.mjs";
import { provideDesktopCanvasService } from "./desktopCanvasHost.mjs";
import { provideDragService } from "./dragHost.mjs";
import { provideInputService } from "./inputHost.mjs";
import { provideMobileGrantsService } from "./mobileGrantsHost.mjs";
import { provideNotificationsService } from "./notificationsHost.mjs";
import { provideOcrService } from "./ocrHost.mjs";
import { providePointerMonitorService } from "./pointerMonitorHost.mjs";
import { provideSelectionService } from "./selectionHost.mjs";
import { provideSettingsKvService } from "./settingsKvHost.mjs";
import { provideSystemContextService } from "./systemContextHost.mjs";
import { provideSystemControlService } from "./systemControlHost.mjs";
import { provideWindowsManageService } from "./windowsManageHost.mjs";

export const name = "plugin-kernel";

export function apply(ctx) {
  provideSystemContextService(ctx);
  provideSystemControlService(ctx);
  provideWindowsManageService(ctx);
  providePointerMonitorService(ctx);
  provideSelectionService(ctx);
  provideComputerControlService(ctx);
  provideInputService(ctx);
  provideMobileGrantsService(ctx);
  provideNotificationsService(ctx);
  provideCaptureService(ctx);
  provideOcrService(ctx);
  provideDragService(ctx);
  provideDesktopCanvasService(ctx);
  provideSettingsKvService(ctx);
}
