import { provideCaptureService } from "./captureHost.mjs";
import { provideComputerControlService } from "./computerControlHost.mjs";
import { provideKernelCountdownsService } from "./countdownsHost.mjs";
import { provideDesktopCanvasService } from "./desktopCanvasHost.mjs";
import { provideDragService } from "./dragHost.mjs";
import { provideInputService } from "./inputHost.mjs";
import { provideMobileGrantsService } from "./mobileGrantsHost.mjs";
import { provideKernelNoticesService } from "./noticesHost.mjs";
import { provideNotificationsService } from "./notificationsHost.mjs";
import { provideOcrService } from "./ocrHost.mjs";
import { providePointerMonitorService } from "./pointerMonitorHost.mjs";
import { provideSelectionService } from "./selectionHost.mjs";
import { provideSettingsKvService } from "./settingsKvHost.mjs";
import { provideSystemContextService } from "./systemContextHost.mjs";
import { provideSystemControlService } from "./systemControlHost.mjs";
import { provideWindowsManageService } from "./windowsManageHost.mjs";

export const name = "plugin-kernel";

const PROVIDERS = [
  ["system-context/v1", provideSystemContextService],
  ["system-control/v1", provideSystemControlService],
  ["windows.manage/v1", provideWindowsManageService],
  ["pointer-monitor/v1", providePointerMonitorService],
  ["selection/v1", provideSelectionService],
  ["computer-control/v1", provideComputerControlService],
  ["input/v1", provideInputService],
  ["mobile-grants/v1", provideMobileGrantsService],
  ["notifications/v1", provideNotificationsService],
  ["capture/v1", provideCaptureService],
  ["ocr/v1", provideOcrService],
  ["drag/v1", provideDragService],
  ["desktop.canvas/v1", provideDesktopCanvasService],
  ["settings.kv/v1", provideSettingsKvService],
  ["kernel.notices/v1", provideKernelNoticesService],
  ["kernel.countdowns/v1", provideKernelCountdownsService],
];

export function apply(ctx) {
  const logger = ctx.logger("plugin-kernel");
  for (const [serviceName, provide] of PROVIDERS) {
    try {
      provide(ctx);
    } catch (error) {
      logger.error(`failed to provide ${serviceName}: ${error?.message ?? error}`);
    }
  }
}
