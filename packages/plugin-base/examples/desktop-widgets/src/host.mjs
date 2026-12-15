import { fuyuDesktopWidgetsV1 } from "fuyu-plugin/services";

export const name = "example-desktop-widget-card";
export const inject = ["clients", "fuyu.desktop-widgets/v1"];

export function apply(ctx) {
  const widgets = ctx.services.get(fuyuDesktopWidgetsV1);
  const placed = [];
  const removed = [];

  const stopRemoved = widgets.on("instanceRemoved", (event) => {
    removed.push(event);
  });
  ctx.effect(() => stopRemoved);

  const ensureCard = async (title = "Desktop Note") => {
    const existing = await widgets.list();
    if (existing.instances.length > 0) {
      return { placed: true, instanceId: existing.instances[0].instanceId, instance: existing.instances[0] };
    }
    const result = await widgets.add({
      widgetId: "sample-note",
      size: "s",
      anchor: "top-right",
      config: { title },
    });
    if (result.placed) {
      placed.push(result.instanceId);
    }
    return result;
  };

  const startupPlacement = ensureCard("Ship E125.6").catch((error) => ({
    placed: false,
    error: String(error?.message ?? error),
  }));

  ctx.clients.handle("placeNote", async (params) => {
    const title = typeof params?.title === "string" && params.title.trim() ? params.title.trim() : "Desktop Note";
    const result = await widgets.add({
      widgetId: "sample-note",
      size: "s",
      anchor: "top-right",
      config: { title },
    });
    if (result.placed) placed.push(result.instanceId);
    return result;
  });

  ctx.clients.handle("state", async () => {
    const initial = await startupPlacement;
    const current = await widgets.list();
    return {
      initial,
      placed: [...placed],
      removed: [...removed],
      activeInstanceIds: current.instances.map((item) => item.instanceId),
    };
  });
}
