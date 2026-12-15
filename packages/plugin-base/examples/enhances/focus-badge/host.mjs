import { focusBaseV1 } from "../services.mjs";

export const name = "example-focus-badge";
export const inject = ["clients"];

export function apply(ctx) {
  let enhanced = false;
  let baseSummary = null;

  const state = () => ({
    core: "badge-ready",
    mode: enhanced ? "enhanced" : "base",
    enhanced,
    baseSummary,
  });

  const publish = () => ctx.clients.publish("state", state());

  ctx.clients.handle("state", () => state());

  ctx.inject([focusBaseV1.name], (inner) => {
    let alive = true;
    const client = inner.services.get(focusBaseV1);
    const offChanged = client.on("changed", (next) => {
      if (!alive) return;
      baseSummary = next;
      publish();
    });
    void client.summary().then((summary) => {
      if (!alive) return;
      enhanced = true;
      baseSummary = summary;
      publish();
    }).catch(() => undefined);
    inner.effect(() => () => {
      alive = false;
      enhanced = false;
      baseSummary = null;
      void offChanged().catch(() => undefined);
      publish();
    });
  });
}
