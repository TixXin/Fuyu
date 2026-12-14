import { pluginMeta, pluginName } from "../../../../../../packages/plugin-base/src/app/pluginNames.mjs";

export const ISLAND_OPENING_MS = 12_000;
export const ISLAND_RETRY_MS = 250;

function senderOf(ctx, notice, caller) {
  const called = typeof caller?.plugin === "string" ? caller.plugin : null;
  return called && pluginMeta(ctx, called)?.source !== "builtin" ? called : notice.pluginId;
}

export function createNoticeDelivery(ctx, island) {
  const pause = (ms) => new Promise((resolve) => void ctx.setTimeout(resolve, ms));

  function toSystem(notice, caller) {
    const pluginId = senderOf(ctx, notice, caller);
    return ctx.rust
      .call("messages.notify", {
        pluginId,
        pluginName: pluginName(ctx, pluginId),
        notice: { sender: notice.pluginId, title: notice.title, body: notice.body, actions: notice.actions, brief: notice.layout === "inline" && notice.actions.length === 0 },
      })
      .catch(() => null);
  }

  return async function deliver(notice, caller) {
    const until = Date.now() + ISLAND_OPENING_MS;
    for (;;) {
      const answer = (await island()?.offer(notice)) ?? { outcome: "away", shown: false };
      if (answer.outcome === "answered") return answer.shown;
      const pushed = await toSystem(notice, caller);
      if (pushed?.route !== "island") return pushed?.shown === true;
      if (answer.outcome === "silent" || Date.now() >= until) return false;
      await pause(ISLAND_RETRY_MS);
    }
  };
}
