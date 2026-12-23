import { defineService } from "@fuyu/plugin-services";

export const kernelNoticesV1 = defineService("kernel.notices/v1", { methods: {}, events: { notice: true } });

export const KERNEL_NOTICE_RECEIVERS = Object.freeze({
  "todos.changed": Object.freeze(["todos"]),
});

export function onKernelNotice(ctx, topic, listener) {
  return ctx.services.get(kernelNoticesV1).on("notice", (notice) => {
    if (notice?.topic === topic) listener(notice.data ?? null);
  });
}

export function provideKernelNoticesService(ctx) {
  const provider = ctx.services.provide(kernelNoticesV1, {});
  for (const [topic, receivers] of Object.entries(KERNEL_NOTICE_RECEIVERS)) {
    ctx.rust.on(topic, (data) => {
      for (const receiver of receivers) provider.emitOwn("notice", { topic, data: data ?? null }, receiver);
    });
  }
  return provider;
}
