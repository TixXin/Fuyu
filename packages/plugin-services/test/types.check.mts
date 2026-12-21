import { RUST_METHODS, aiV1, askV1, calendarV1, desktopCanvasV1, fuyuDesktopWidgetsV1, searchV1, settingsKvV1, textActionsV1, defineService, fileShelfV1, remindersV1, timersV1, translatorV1, type DesktopWidgetInstance, type PlatformSupport, type RustMethods, type ServiceClient, type ServiceImpl, type ServiceProvider, type Timer } from "@fuyu/plugin-services";

declare const timers: ServiceClient<typeof timersV1>;
const listed: Promise<{ timers: Timer[]; at: number }> = timers.list();
void listed;
void timers.start({ kind: "countdown", durationMs: 60_000 });
void timers.start({ kind: "stopwatch" });
void timers.adopt({ timers: [] }).then((result) => result.added + result.timers.length);
// @ts-expect-error adopt needs { timers }
void timers.adopt({});
// @ts-expect-error a countdown needs its duration
void timers.start({ kind: "countdown" });
// @ts-expect-error pause needs the id
void timers.pause();
void timers.on("due", (data) => data.timer.id.length);
// @ts-expect-error the service declares no such event
void timers.on("tick", () => {});

declare const reminders: ServiceClient<typeof remindersV1>;
void reminders.push({ id: "due-1", source: "todos.due", icon: "flag", title: "Due today", detail: "Ship it" }).then((result) => result.shown);
// @ts-expect-error a reminder needs an icon the island knows
void reminders.push({ id: "x", source: "y", icon: "rocket", title: "z" });

declare const calendar: ServiceClient<typeof calendarV1>;
void calendar.events({}).then((result) => result.events.map((event) => event.meetingLink ?? event.title));
void calendar.events({ refresh: true }).then((result) => result.problems.map((problem) => problem.reason));
// @ts-expect-error refresh is a boolean
void calendar.events({ refresh: "yes" });
void calendar.sources().then((result) => result.sources.map((source) => (source.kind === "caldav" ? source.host : source.name)));
void calendar.on("changed", () => {});

declare const shelf: ServiceClient<typeof fileShelfV1>;
void shelf.list().then((result) => result.items.map((item) => (item.missing ? item.name : item.path)));
void shelf.add({ paths: ["/tmp/shot.png"] }).then((result) => result.items.map((item) => item.addedAt + item.size));
// @ts-expect-error add needs the paths
void shelf.add({});

declare const translator: ServiceClient<typeof translatorV1>;
void translator.rewrite({ text: "hi", task: "polish" }, { onProgress: (chunk) => chunk.piece.length });
void translator.engines().then((result) => result.engines.map((entry) => [entry.hasSecret, entry.label?.en, entry.defaultModel]));
void translator.translate({ text: "hi", direction: "auto", engine: { engine: "deepl", model: "deepl-pro" } });
void translator.on("changed", () => {});
declare const ai: ServiceClient<typeof aiV1>;
void ai.ask({ messages: [{ role: "user", text: "hi", images: ["data:image/png;base64,AA=="] }] }, { onProgress: (chunk) => chunk.piece.length }).then((answer) => [answer.text, answer.local]);
// @ts-expect-error only user and assistant turns
void ai.ask({ messages: [{ role: "system", text: "hi" }] });
void ai.status({}).then((status) => [status.ready, status.local, status.engine]);
declare const quickAsk: ServiceClient<typeof askV1>;
void quickAsk.open({ text: "why" }).then((result) => result.opened);
void quickAsk.on("open", (event) => event.text.length);
// @ts-expect-error the question is text
void quickAsk.open({ text: 1 });
declare const textActions: ServiceClient<typeof textActionsV1>;
void textActions.actions({ text: "hello", locale: "en" }).then((result) => result.actions.map((action) => [action.id, action.label, action.note, action.icon]));
void textActions.run({ id: "upper", text: "hello" }).then((result) => result.text?.length);
void textActions.on("open", (event) => event.text.length);
// @ts-expect-error run needs the action id
void textActions.run({ text: "hello" });
declare const search: ServiceClient<typeof searchV1>;
void search.open({ query: "rag" }).then((result) => result.opened);
void search.on("open", (event) => event.query.length);
// @ts-expect-error translate does not stream
void translator.translate({ text: "hi", direction: "auto" }, { onProgress: (chunk: string) => chunk });

const impl: ServiceImpl<typeof translatorV1> = {
  translate: ({ text }) => ({ text, engine: "deepseek" }),
  rewrite: async ({ text }, caller) => {
    caller.progress({ piece: text });
    return { text, engine: "openai" };
  },
  engines: () => ({ engines: [] }),
};
void impl;

declare const provider: ServiceProvider<typeof timersV1>;
provider.emit("changed", { timers: [], at: 0 });
provider.emit("changed", { timers: [], at: 0 }, "@ann/target");
// @ts-expect-error the payload of due is a timer, not a list
provider.emit("due", { timers: [], at: 0 });

declare const desktopWidgets: ServiceClient<typeof fuyuDesktopWidgetsV1>;
void desktopWidgets.status().then((status) => [status.supported, status.enabled, status.visible, status.locked, status.displays?.[0]?.id]);
void desktopWidgets.list().then((result) => {
  const first: DesktopWidgetInstance | undefined = result.instances[0];
  return first?.ownerPlugin;
});
void desktopWidgets.add({ widgetId: "note", size: "m", anchor: "top-right", chrome: "glass", config: { title: "Hi" } }).then((res) => (res.placed ? res.instanceId : res.reason));
void desktopWidgets.update({ instanceId: "note", hidden: true, config: { title: "Updated" } }).then((res) => (res.updated ? res.instance?.hidden : res.reason));
void desktopWidgets.remove({ instanceId: "note" }).then((res) => res.removed);
void desktopWidgets.on("instanceAdded", (ev) => ev.instance.instanceId.length);
void desktopWidgets.on("instanceRemoved", (ev) => ev.ownerPlugin.length);
void desktopWidgets.on("instanceChanged", (ev) => ev.change.length);
// @ts-expect-error add requires widgetId
void desktopWidgets.add({});
// @ts-expect-error unknown event name
void desktopWidgets.on("stateChanged", () => {});

declare const desktopCanvas: ServiceClient<typeof desktopCanvasV1>;
void desktopCanvas.displays().then((res) => res.displays[0]?.monitorKey);
void desktopCanvas.state().then((st) => [st.supported, st.plugins[0]?.id]);
void desktopCanvas.pickMedia({ mode: "file" }).then((media) => media?.paths[0]);
void desktopCanvas.on("grantDecision", (ev) => [ev.pluginId, ev.granted]);
// @ts-expect-error invalid media mode
void desktopCanvas.pickMedia({ mode: "disk" });

declare const settingsKv: ServiceClient<typeof settingsKvV1>;
void settingsKv.keys().then((res) => res.keys[0]?.permission);
void settingsKv.get({ key: "fuyu-desktop-widgets" }).then((snap) => [snap.raw, snap.version, snap.bootstrapping]);
void settingsKv.cas({ key: "fuyu-desktop-widgets", before: null, after: "{}" }).then((res) => [res.conflict, res.version]);
void settingsKv.on("changed", (ev) => ev.keys[0]?.length);

type Echo = { echo(params: { text: string; count?: number }): { text: string } };
const echoV1 = defineService<Echo>("demo.echo/v1", { methods: { echo: true } });
void echoV1;

type Leaky = { open(): { close: () => void } };
// @ts-expect-error a method cannot return a function across the boundary
defineService<Leaky>("demo.leaky/v1", { methods: { open: true } });

type Incomplete = { a(): null; b(): null };
// @ts-expect-error every declared method must be listed
defineService<Incomplete>("demo.incomplete/v1", { methods: { a: true } });

type Streams = { run(params: { text: string }): null };
// @ts-expect-error a method with progress must say so
defineService<Streams, {}, { run: string }>("demo.streams/v1", { methods: { run: true } });
defineService<Streams, {}, { run: string }>("demo.streams/v1", { methods: { run: { progress: true } } });

type Clash = { on(): null };
// @ts-expect-error on is reserved for events
defineService<Clash>("demo.clash/v1", { methods: { on: true } });

type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false;
const supportShape: Same<PlatformSupport, { os: string; unsupported: Array<string>; devBuild: boolean; storePackage: boolean }> = true;
const supportResult: Same<RustMethods["app.platformSupport"]["result"], PlatformSupport> = true;
const versionParams: RustMethods["app.version"]["params"] = null;
// @ts-expect-error app.echo needs its value
const echoParams: RustMethods["app.echo"]["params"] = {};
const marked: readonly string[] = RUST_METHODS;
// @ts-expect-error the list holds only the marked methods
const unmarked: (typeof RUST_METHODS)[number] = "app.nope";
void [supportShape, supportResult, versionParams, echoParams, marked, unmarked];
