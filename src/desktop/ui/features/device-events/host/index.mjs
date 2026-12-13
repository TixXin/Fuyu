import { systemContextV1 } from "@fuyu/plugin-services";
import { provideCaptureService } from "./captureHost.mjs";
import { provideComputerControlService } from "./computerControlHost.mjs";
import { provideDragService } from "./dragHost.mjs";
import { provideInputService } from "./inputHost.mjs";
import { provideMobileGrantsService } from "./mobileGrantsHost.mjs";
import { provideNotificationsService } from "./notificationsHost.mjs";
import { provideOcrService } from "./ocrHost.mjs";
import { providePointerMonitorService } from "./pointerMonitorHost.mjs";
import { provideSelectionService } from "./selectionHost.mjs";
import { provideSystemControlService } from "./systemControlHost.mjs";
import { provideWindowsManageService } from "./windowsManageHost.mjs";

export const name = "device-events";

const EVENT = "systemContext.changed";

export function apply(ctx) {
  const provider = ctx.services.provide(systemContextV1, {
    snapshot: () => ctx.rust.call("systemContext.snapshot", null),
  });
  provider.onInterest((events) => {
    void ctx.rust.call("systemContext.watch", { events }).catch((error) => ctx.logger("system-context").warn(error));
  });
  ctx.effect(() => () => void ctx.rust.call("systemContext.watch", { events: [] }).catch(() => null), "system-context.watch");
  ctx.rust.on(EVENT, (message) => {
    if (message && typeof message.kind === "string" && Object.hasOwn(systemContextV1.events, message.kind)) provider.emit(message.kind, message.data ?? null);
  });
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
}
