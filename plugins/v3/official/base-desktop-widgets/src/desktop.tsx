import type { WindowContext } from "@fuyu/plugin-base";

export default function apply(ctx: WindowContext) {
  const handle = ctx.slots.define("desktop.widget/v1");
  const sync = () => {
    const owners: Record<string, string[]> = {};
    for (const item of handle.list()) {
      if (!item.plugin || !item.id) continue;
      const list = owners[item.plugin] ?? [];
      if (!list.includes(item.id)) list.push(item.id);
      owners[item.plugin] = list;
    }
    void ctx.host.call("syncSlotOwners", { owners }).catch(() => undefined);
  };
  sync();
  const stop = handle.onChange(() => sync());
  return () => {
    void stop();
    void handle.dispose();
  };
}
