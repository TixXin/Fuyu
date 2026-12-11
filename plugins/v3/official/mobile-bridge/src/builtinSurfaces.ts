import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { actionsV1, commandsV1, computerControlV1, fileShelfV1, mediaV1, systemControlV1, timersV1 } from "@fuyu/plugin-services";
import { desktopSurface, type DesktopClient } from "./desktopSurface.ts";
import { actionsSurface, type ActionsClient } from "./actionsSurface.ts";
import { MEDIA_OWNER, MEDIA_SURFACE, mediaSurface, phoneTrack, type MediaClient } from "./mediaSurface.ts";
import { islandNotices } from "./shelfNotices.ts";
import { shelfSurface, type ShelfClient } from "./shelfSurface.ts";
import { ShelfTransfers, type ShelfFileClient } from "./shelfTransfer.ts";
import type { SurfaceHub } from "./surfaces.ts";
import type { CommandsClient } from "./viewSurface.ts";
import { phoneSystem, SYSTEM_OWNER, SYSTEM_SURFACE, systemSurface, type SystemClient } from "./systemSurface.ts";
import { phoneTimers, TIMERS_OWNER, TIMERS_SURFACE, timersSurface, type TimersClient } from "./timersSurface.ts";

type Off = () => unknown;

export function addBuiltinSurfaces(ctx: Context, hub: SurfaceHub): Off {
  const media = ctx.services.get(mediaV1) as unknown as MediaClient;
  const system = ctx.services.get(systemControlV1) as unknown as SystemClient;
  const timers = ctx.services.get(timersV1) as unknown as TimersClient;
  hub.addBuiltin(mediaSurface(media));
  hub.addBuiltin(systemSurface(system));
  hub.addBuiltin(timersSurface(timers));
  const shelf = ctx.services.get(fileShelfV1) as unknown as ShelfClient & ShelfFileClient;
  const transfers = new ShelfTransfers(join(ctx.dataDir, "received"), shelf, islandNotices(ctx));
  hub.addBuiltin(shelfSurface(shelf, transfers));
  hub.addBuiltin(actionsSurface(ctx.services.get(actionsV1) as unknown as ActionsClient));
  hub.addBuiltin(desktopSurface((ctx.services.get(computerControlV1) ?? null) as unknown as DesktopClient | null));
  hub.commands = (ctx.services.get(commandsV1) ?? null) as unknown as CommandsClient | null;
  const offs: Off[] = [
    () => {
      hub.views.stop();
      hub.commands = null;
    },
    ctx.setInterval(() => transfers.sweep(), 15_000),
    () => transfers.stop(),
    media.on("changed", (track) => void hub.publish(MEDIA_OWNER, MEDIA_SURFACE, "changed", phoneTrack(track))),
    timers.on("changed", ({ timers: all, at }) => void hub.publish(TIMERS_OWNER, TIMERS_SURFACE, "changed", phoneTimers(all, at))),
    system.on("changed", () => {
      if (!hub.watched(SYSTEM_OWNER, SYSTEM_SURFACE)) return;
      void system
        .snapshot()
        .then((snapshot) => hub.publish(SYSTEM_OWNER, SYSTEM_SURFACE, "changed", phoneSystem(snapshot)))
        .catch(() => undefined);
    }),
  ];
  return () => {
    for (const off of offs) void off();
  };
}
