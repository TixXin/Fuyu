export const SDK_TYPE_PROBE = `import {
  Service,
  build,
  check,
  defineService,
  isServiceDefinition,
  pack,
  type Context,
  type HostContext,
  type WindowContext,
} from "fuyu-plugin";
import { startHost, type HostContext as HostOnlyContext } from "fuyu-plugin/host";
import { HostCallError, usePluginLocale, type WindowContext as UiWindowContext } from "fuyu-plugin/ui";
import { assert as check2, createTestHost, json, test as testCase, type TestHost } from "fuyu-plugin/testing";
import { SLOTS, SLOT_THEME } from "fuyu-plugin/protocol";
import { VIEW_PROTOCOL_VERSION, adaptViewForSurface, createViewDocument, metricBlock, validateViewDocument, type ViewDocument } from "fuyu-plugin/view";
import fuyuEslint from "fuyu-plugin/eslint";
import {
  commandsV1,
  marketV1,
  pluginConfigV1,
  timersV1,
  todosV1,
} from "fuyu-plugin/services";

const customV1 = defineService<{ ping(x: { ok: boolean }): { pong: boolean } }>("custom.demo/v1", {
  methods: { ping: true },
});

export function verifySplitContexts(hostCtx: HostContext, hostCtx2: HostOnlyContext, winCtx: WindowContext, winCtx2: UiWindowContext) {
  const dir: string = hostCtx.dataDir;
  const opened: Promise<void> = hostCtx2.island.open();
  const locale = usePluginLocale(winCtx);
  const err = new HostCallError("not-ready", "host disconnected");
  const collapsed = winCtx2.island.collapse();
  const off = winCtx2.slots.add("island.collapsed/v1", {
    id: "chip",
    shown: (context) => Boolean(context),
    width: (context) => (context ? 64 : 48),
    component: () => null,
  });
  const viewDoc: ViewDocument = createViewDocument(metricBlock({ value: "42", label: "Ready" }));
  const viewCheck = validateViewDocument(viewDoc);
  const viewTray = adaptViewForSurface(viewDoc, "tray");
  return { dir, opened, locale, errCode: err.code, collapsed, off, viewProtocol: VIEW_PROTOCOL_VERSION, viewOk: viewCheck.ok, viewTray };
}

export function verifyTypes(ctx: Context) {
  const dir: string = ctx.dataDir;
  const off1 = ctx.setTimeout(() => {}, 100);
  const off2 = ctx.setInterval(() => {}, 1000);
  const slept: Promise<void> = ctx.sleep(10);
  const timerClient = ctx.services.get(timersV1);
  const todoClient = ctx.services.get(todosV1);
  const cmdClient = ctx.services.get(commandsV1);
  const cfgClient = ctx.services.get(pluginConfigV1);
  const marketClient = ctx.services.get(marketV1);
  const customClient = ctx.services.get(customV1);
  ctx.clients.publish("tick", { dir });
  ctx.commands.register("ping", () => ({ ok: true }));
  const cfg = ctx.config.get<{ count: number }>();
  const fetched = ctx.http.fetch("https://example.com");
  const wins = ctx.windows.list();
  const hostCall = ctx.host.call("list");
  const hostOff = ctx.host.on("timers", () => {});
  const slotOff = ctx.slots.add("island.page/v1", { id: "x", component: () => null });
  return {
    Service,
    build,
    check,
    pack,
    isServiceDefinition,
    startHost,
    check2,
    createTestHost,
    json,
    testCase,
    probeHost: (host: TestHost) => host.expectNotified({ title: /done/ }).body,
    SLOTS,
    SLOT_THEME,
    lintRules: fuyuEslint.configs.recommended.map((config) => Object.keys(config.rules)),
    off1,
    off2,
    slept,
    timerClient,
    todoClient,
    cmdClient,
    cfgClient,
    marketClient,
    customClient,
    cfg,
    fetched,
    wins,
    hostCall,
    hostOff,
    slotOff,
  };
}
`;

export const TIMERS_PROVIDER_STUB = `export const name = "timers-stub";
export function apply(ctx) {
  const timersV1 = {
    name: "timers/v1",
    methods: { list: {}, start: {}, pause: {}, resume: {}, extend: {}, remove: {}, dismissRinging: {} },
    events: { changed: {}, due: {} },
  };
  ctx.services.provide(timersV1, {
    list: () => ({ timers: [], at: Date.now() }),
    start: () => ({ timer: null }),
    pause: () => ({}),
    resume: () => ({}),
    extend: () => ({}),
    remove: () => ({ removed: false }),
    dismissRinging: () => ({ removed: 0 }),
  });
}
`;

export const RENDER_SLOT_TEST = `import { assert, renderSlot, test } from "fuyu-plugin/testing";
import { useState } from "react";

test("a click redraws the component", async (t) => {
  const plugin = (ctx: any) => {
    const Counter = () => {
      const [count, setCount] = useState(0);
      return <button type="button" onClick={() => setCount(count + 1)}>{count}</button>;
    };
    ctx.slots.add("island.page/v1", { id: "counter", title: "Counter", component: Counter });
  };
  const view = await renderSlot(plugin);
  t.after(() => view.unmount());
  assert.equal(view.container.textContent, "0");
  await view.click("button");
  assert.equal(view.container.textContent, "1");
});
`;
