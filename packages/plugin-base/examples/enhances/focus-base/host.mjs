import { focusBaseV1 } from "../services.mjs";

export const name = "example-focus-base";
export const inject = ["clients"];

export function apply(ctx) {
  let sessions = 1;
  const label = "Deep Work";
  const snapshot = () => ({ label, sessions });

  const provider = ctx.services.provide(focusBaseV1, {
    summary: () => snapshot(),
    bump: () => {
      sessions += 1;
      const next = snapshot();
      provider.emit("changed", next);
      ctx.clients.publish("summary", next);
      return next;
    },
  });

  ctx.clients.handle("summary", () => snapshot());
}
