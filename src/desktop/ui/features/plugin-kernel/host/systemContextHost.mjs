import { systemContextV1 } from "@fuyu/plugin-services";

const EVENT = "systemContext.changed";

export function provideSystemContextService(ctx) {
  const provider = ctx.services.provide(systemContextV1, {
    snapshot: () => ctx.rust.call("systemContext.snapshot", null),
  });
  provider.onInterest((events) => {
    void ctx.rust.call("systemContext.watch", { events }).catch((error) => ctx.logger("system-context").warn(error));
  });
  ctx.effect(() => () => void ctx.rust.call("systemContext.watch", { events: [] }).catch(() => null), "system-context.watch");
  ctx.rust.on(EVENT, (message) => {
    if (message && typeof message.kind === "string" && Object.hasOwn(systemContextV1.events, message.kind)) {
      provider.emit(message.kind, message.data ?? null);
    }
  });
  return provider;
}
