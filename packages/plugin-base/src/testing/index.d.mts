/// <reference lib="dom" />
import type { Context } from "cordis";
import type { Host, LogEntry, PluginStatus, PluginState, HostClock } from "../host/index.mjs";
import type { Json, PluginWindowState, ServiceDefinitionLike, ServiceImpl, ServiceProvider } from "../services.mjs";
import type { LocaleId } from "../protocol.mjs";
import type { AppTestHost } from "../app/testing.mjs";
import type { SlotPropsMap } from "../slot-props.mjs";

export type * from "../app/testing.mjs";
export * from "./runner.mjs";

/** The environment variable `fuyu-plugin test` sets to the folder it built the plugin into. */
export declare const PLUGIN_ENV: "FUYU_TEST_PLUGIN";
/** How long `idle()` waits before it fails, unless told otherwise. */
export declare const IDLE_TIMEOUT_MS: 5000;

/** The request a fake answer gets: a standard `Request`. */
export interface FakeRequest {
  readonly url: string;
  readonly method: string;
  readonly headers: { get(name: string): string | null; has(name: string): boolean };
  text(): Promise<string>;
  json(): Promise<any>;
}

/** A standard `Response` (`new Response(...)`, or `json(...)` below). */
export interface FakeResponse {
  readonly status: number;
  readonly ok: boolean;
  readonly bodyUsed: boolean;
  readonly headers: unknown;
  text(): Promise<string>;
  json(): Promise<any>;
  clone(): FakeResponse;
}

/** What a fake request may be answered with: a `Response`, a status code, anything else sent back as JSON, or a function of the request returning one (throw to fail it). */
export type FetchReply = FakeResponse | number | Json | ((request: FakeRequest) => FakeResponse | number | Json | Promise<FakeResponse | number | Json>);
export type FetchMatch = string | RegExp | ((request: FakeRequest) => boolean);

export interface FetchRecord {
  url: string;
  method: string;
  headers: Record<string, string>;
  body: string | null;
}

/**
 * `ctx.http.fetch` of the plugin under test. The host still checks `fuyu.network` first, as Fuyu does: a host the
 * package does not declare fails with `undeclared-network` and never reaches the fake.
 */
export declare class FakeFetch {
  /** Every request that reached the fake, oldest first. */
  readonly requests: FetchRecord[];
  readonly fetch: (input: any, init?: any) => Promise<FakeResponse>;
  /**
   * Answers requests that match: a URL (`"https://api.example.com/items"` also matches its paths and queries), a URL
   * after a method (`"POST https://…"`), a RegExp or a function of the request. Later routes win.
   */
  route(match: FetchMatch, reply: FetchReply): this;
  /** Answers every request no route matches. Without one, such a request fails like a dropped network: `TypeError: fetch failed`. */
  fallback(reply: FetchReply | null): this;
  /** Forgets the routes, the fallback and the recorded requests. */
  reset(): this;
}

/** A JSON `Response` with `content-type: application/json`. */
export declare function json(data: unknown, init?: { status?: number; statusText?: string; headers?: Record<string, string> }): FakeResponse;

export interface FakeTimer {
  id: number;
  /** The fake time it is due at. */
  at: number;
  /** The milliseconds it was set for. */
  delay: number;
  repeat: boolean;
  dueIn: number;
}

/**
 * The clock behind the plugin's `ctx.setTimeout`, `ctx.setInterval` and `ctx.sleep`. It moves only when the test moves
 * it, and it touches nothing else: the global `setTimeout` and `Date.now()` stay real.
 */
export declare class FakeClock implements HostClock {
  constructor(now?: number);
  /** The fake time, in milliseconds since 1970. */
  now(): number;
  /** Moves the time forward, running every timer that comes due on the way, in order, and waits for the work each one starts. */
  advance(ms: number): Promise<void>;
  /** Runs the timers that are due now. */
  runDue(): Promise<void>;
  /** Moves to the next timer and runs it; `false` when there is none. */
  next(): Promise<boolean>;
  /** Runs timers until none is left and says how many ran. Fails after `limit` runs, which an interval that never stops reaches. */
  runAll(options?: { limit?: number }): Promise<number>;
  /** The timers waiting, soonest first. */
  timers(): FakeTimer[];
  pending(): number;
  setTimeout(callback: (...args: any[]) => void, ms?: number, ...args: any[]): unknown;
  clearTimeout(handle: any): void;
  setInterval(callback: (...args: any[]) => void, ms?: number, ...args: any[]): unknown;
  clearInterval(handle: any): void;
}

export interface ServiceCall {
  service: string;
  method: string;
  params: any;
  plugin: string | null;
  window: string | null;
}

/** A fake provider: the methods it was given answer, the others fail with `not-faked`. Every call is recorded. */
export interface FakeService<S> extends ServiceProvider<S> {
  readonly name: string;
  calls(method?: string): ServiceCall[];
}

export type FakeImpl<S> = Partial<ServiceImpl<S>>;

export interface PublishedMessage {
  topic: string;
  data: any;
}

/** A value to look for: a function that decides, a RegExp for a string, or an object whose listed fields must match. */
export type Pattern = ((value: any) => boolean) | RegExp | Json | { [key: string]: Pattern };

export interface TestHostOptions {
  /** The folder `fuyu-plugin build` wrote. Defaults to the one `fuyu-plugin test` built, from `FUYU_TEST_PLUGIN`. */
  plugin?: string;
  /** Files put in the plugin's `ctx.dataDir` before it starts: text, bytes, or anything else saved as JSON. Keys are paths with `/`. */
  data?: Record<string, string | Uint8Array | Json>;
  /** Saved settings (`ctx.config`) before the plugin starts. */
  config?: Record<string, Json>;
  /** Secrets (`secrets/v1`) the plugin finds stored. */
  secrets?: Record<string, string>;
  /** Fake providers present before the plugin starts, as `[definition, fake]`. Some of the app's services have a default fake. */
  services?: ReadonlyArray<readonly [ServiceDefinitionLike, Record<string, (params: any, caller: any) => unknown>]>;
  /** How requests no route matches are answered. Without it they fail like a dropped network. */
  fetch?: FetchReply;
  /** The fake clock's start time (default: now). */
  now?: number;
  /** The interface language (default `zh-CN`). */
  locale?: LocaleId;
  /** The Fuyu version the host reports. */
  appVersion?: string;
}

/**
 * A real plugin host in this process with the plugin under test loaded as a development plugin: Cordis, services,
 * window methods, commands, settings and the network declarations work as in Fuyu. Only what reaches the system or
 * the network is fake: `fetch`, the clock of `ctx` timers, and the app behind secrets, plugin windows and hotkeys.
 */
export interface TestHost extends AppTestHost {
  readonly id: string;
  /** The plugin's `ctx.dataDir`. */
  readonly dataDir: string;
  /** The temporary folder the host runs in; `stop()` deletes it. */
  readonly dir: string;
  /** The built plugin. */
  readonly root: string;
  readonly host: Host;
  /** The host's root context, for anything this object does not cover. */
  readonly ctx: Context;
  readonly clock: FakeClock;
  readonly fetch: FakeFetch;
  /** Every call the plugin made to a fake service, oldest first. */
  readonly calls: ServiceCall[];
  /** Everything the plugin sent with `ctx.clients.publish`, as windows get it (through JSON). */
  readonly published: PublishedMessage[];
  readonly logs: LogEntry[];
  /** The plugin's state as Fuyu's settings show it, `null` before it is loaded. */
  status(): PluginStatus | null;
  /**
   * Waits until the plugin has finished what it started: loading, calls to fake services, fake requests, and timers that
   * are due. Fails after `timeoutMs`. Work the plugin does on its own (real files, child processes) is not tracked.
   */
  idle(options?: { timeoutMs?: number }): Promise<void>;
  /** Calls a method the plugin registered with `ctx.clients.handle`, as a window would (through JSON). */
  call<T = any>(method: string, params?: unknown, options?: { window?: string }): Promise<T>;
  /** Runs a command the plugin registered with `ctx.commands.register`. */
  command<T = any>(command: string, args?: unknown): Promise<T>;
  /** Provides a fake service until `dispose()`. A plugin waiting for it starts after `await host.idle()`. */
  provide<S extends ServiceDefinitionLike>(definition: S, fake: FakeImpl<S>): FakeService<S>;
  /** The saved settings with their defaults, as `ctx.config.get()` returns them. */
  config<T extends Record<string, any> = Record<string, Json>>(): Promise<T>;
  /** Saves settings as the settings page does: checked against `fuyu.config`, then `ctx.config.onChange` runs. */
  setConfig<T extends Record<string, any> = Record<string, Json>>(patch: Partial<T>): Promise<T>;
  /** A file in `ctx.dataDir` as text, `null` when it is not there. */
  readData(path: string): string | null;
  readJson<T = any>(path: string): T | null;
  writeData(path: string, value: string | Uint8Array | Json): void;
  /** The plugin's stored secrets. */
  secrets(): Record<string, string>;
  /** The plugin windows it has open. */
  windows(): Promise<PluginWindowState[]>;
  /** Sends a window event (`moved`, `resized`, `closed`, …) to `ctx.windows.onEvent`. */
  windowEvent(windowId: string, type: string, extra?: Record<string, unknown>): Promise<void>;
  /** Switches the interface language; `ctx.locale.onChange` listeners run. */
  setLocale(locale: LocaleId): Promise<void>;
  /** Turns the plugin off, as the switch in Fuyu's settings does: everything it set up is undone. */
  disable(): Promise<void>;
  enable(): Promise<void>;
  /** Turns the plugin off and on again; its data folder stays. */
  restart(): Promise<void>;
  /** Fails unless the plugin is in this state (default `running`); the message says what it waits for and its last errors. */
  expectStatus(state?: PluginState): PluginStatus;
  /** Returns the first call to a fake service that matches, or fails listing the calls made. */
  expectCalled(service: ServiceDefinitionLike | string, method?: string, params?: Pattern): ServiceCall;
  /** Returns the data of the last message published to `topic` that matches, or fails listing what was published. */
  expectPublished<T = any>(topic: string, data?: Pattern): T;
  /** Stops the host and deletes its folder. */
  stop(): Promise<void>;
}

export declare function createTestHost(options?: TestHostOptions): Promise<TestHost>;

export declare function matches(value: unknown, pattern: Pattern): boolean;

/** What `renderSlot` takes: the default export of a window entry (`src/island.tsx`, `src/settings.tsx`, …). */
export type WindowPlugin = ((ctx: any) => unknown) | { apply(ctx: any): unknown };

export interface RenderSlotOptions<K extends keyof SlotPropsMap = "island.page/v1"> {
  /** The slot to draw (default `island.page/v1`). */
  slot?: K;
  /** Which of the plugin's items in that slot; the first one when left out. */
  id?: string;
  /** A test host: `ctx.host.call` reaches the plugin's `ctx.clients.handle`, its `ctx.clients.publish` reaches `ctx.host.on`, and services nobody fakes here come from the host. */
  host?: TestHost;
  /** Without a host: answers for `ctx.host.call`, a value or a function of the params. A method left out fails with `no-method`. */
  calls?: Record<string, unknown>;
  /** Fakes for `ctx.services.get(…)` in the window, as `[definition, fake]`. A method left out fails with `not-faked`. */
  services?: ReadonlyArray<readonly [ServiceDefinitionLike, Record<string, (params: any) => unknown>]>;
  /** The interface language (default `zh-CN`). */
  locale?: LocaleId;
  /** Props for the component, over the ones the slot passes. */
  props?: Partial<SlotPropsMap[K]> & Record<string, unknown>;
  /** The window name `ctx.host.call` reports (default: from the slot, e.g. `island`). */
  window?: string;
  /** The plugin id without a host (default `test-plugin`). */
  plugin?: string;
}

export type RenderTarget = string | Element;

/** A slot component drawn into a jsdom document by `renderSlot`. Each action waits until the DOM stops changing. */
export interface RenderedSlot {
  /** The `.plugin-slot` element the component is drawn in. */
  readonly container: HTMLElement;
  readonly document: Document;
  readonly window: Window & typeof globalThis;
  /** The item the plugin registered, with its meta. */
  readonly item: { id: string; component: unknown; [meta: string]: unknown };
  /** Every `ctx.host.call` the window made, oldest first. */
  readonly calls: Array<{ method: string; params: any }>;
  /** What the window asked of Fuyu: `settings.open`, `island.open`, `island.openBuiltin`, `island.collapse`. */
  readonly notes: Array<{ kind: string; page?: string | null }>;
  html(): string;
  text(): string;
  find<E extends Element = HTMLElement>(selector: string): E | null;
  findAll<E extends Element = HTMLElement>(selector: string): E[];
  /** The innermost element whose text is this (trimmed) or matches the RegExp; fails listing the text shown. */
  getByText<E extends Element = HTMLElement>(text: string | RegExp): E;
  /** Waits for the host (when there is one) and for React, until the DOM stops changing. */
  idle(): Promise<void>;
  click(target: RenderTarget): Promise<void>;
  /** Sets the value of an input, textarea or select and fires `input` and `change`. */
  input(target: RenderTarget, value: string): Promise<void>;
  /** Fires `keydown` with this `key`. */
  press(target: RenderTarget, key: string, init?: KeyboardEventInit): Promise<void>;
  /** Delivers a message to `ctx.host.on(topic)`, as if the host code published it. */
  emit(topic: string, data?: unknown): Promise<void>;
  /** Sends an event from one of the fakes in `services`. */
  serviceEvent(service: ServiceDefinitionLike | string, event: string, data?: unknown): Promise<void>;
  setLocale(locale: LocaleId): Promise<void>;
  rerender(props?: Record<string, unknown>): Promise<void>;
  /** Unmounts the component and undoes everything the window code set up. */
  unmount(): Promise<void>;
}

/**
 * Runs a window entry the way Fuyu's windows load it and draws one of its slot items into a jsdom document, so a test
 * can look at the DOM and click through it. Needs `jsdom` installed in the plugin project. Pass a test host to run the
 * host code too.
 */
export declare function renderSlot<K extends keyof SlotPropsMap = "island.page/v1">(plugin: WindowPlugin, options?: RenderSlotOptions<K>): Promise<RenderedSlot>;
