import type { CommandActionResult, CommandView, CommandViewPatch } from "./command-views.mjs";

export * from "./command-views.mjs";

export type Json = null | boolean | number | string | readonly Json[] | { readonly [key: string]: Json };

export interface MethodOptions {
  readonly timeoutMs?: number;
  readonly progress?: true;
}

export interface EventOptions {}

/**
 * What `defineService` returns: a versioned name and the methods and events it declares.
 * `types` exists only in the type system and carries the method, event and progress types.
 */
export interface ServiceDefinitionLike<M = any, E = any, P = any> {
  readonly name: string;
  readonly methods: { readonly [K in keyof M]: MethodOptions };
  readonly events: { readonly [K in keyof E]: EventOptions };
  readonly types?: { methods: M; events: E; progress: P };
}

type TypesOf<S> = S extends { readonly types?: infer T } ? NonNullable<T> : {};
type Members<S, K extends "methods" | "events"> = S extends { readonly [Key in K]: infer T } ? keyof T : never;

export type MethodsOf<S> = TypesOf<S> extends { methods: infer M } ? M : { [K in Members<S, "methods">]: (params?: any) => any };
export type EventsOf<S> = TypesOf<S> extends { events: infer E } ? E : { [K in Members<S, "events">]: any };
export type ProgressOf<S> = TypesOf<S> extends { progress: infer P } ? P : { [K in Members<S, "methods">]: any };

type ParamOf<F> = F extends (...args: infer A) => any ? (A extends [] ? undefined : A extends [(infer P)?] ? ([] extends A ? P | undefined : P) : never) : never;
type ResultOf<F> = F extends (...args: any[]) => infer R ? Awaited<R> : never;
type ChunkOf<P, K> = K extends keyof P ? P[K] : never;

export interface Caller<Chunk = never> {
  readonly plugin?: string;
  readonly window?: string;
  readonly limited?: boolean;
  progress(chunk: Chunk): void;
  /** Aborted when a caller in the same window cancels, the call runs out of time or the provider goes away. Only calls answered in that window have it. From Fuyu 0.4.2-beta.1. */
  readonly signal?: AbortSignal;
}

/** `signal` cancels a call answered in the same window: it fails with `canceled` and the provider's `caller.signal` is aborted. Calls that go to the plugin host ignore it. From Fuyu 0.4.2-beta.1. */
export type CallOptions<Chunk = never> = { timeoutMs?: number; signal?: AbortSignal } & ([Chunk] extends [never] ? { onProgress?: undefined } : { onProgress?: (chunk: Chunk) => void });

/** What a provider writes: each declared method, given the params and who called. */
export type ServiceImpl<S> = {
  [K in keyof MethodsOf<S>]: (params: ParamOf<MethodsOf<S>[K]>, caller: Caller<ChunkOf<ProgressOf<S>, K>>) => ResultOf<MethodsOf<S>[K]> | Promise<ResultOf<MethodsOf<S>[K]>>;
};

/** What a user gets: every declared method returns a promise, wherever it is called from. */
export type ServiceClient<S> = {
  readonly [K in keyof MethodsOf<S>]: undefined extends ParamOf<MethodsOf<S>[K]>
    ? (params?: ParamOf<MethodsOf<S>[K]>, options?: CallOptions<ChunkOf<ProgressOf<S>, K>>) => Promise<ResultOf<MethodsOf<S>[K]>>
    : (params: ParamOf<MethodsOf<S>[K]>, options?: CallOptions<ChunkOf<ProgressOf<S>, K>>) => Promise<ResultOf<MethodsOf<S>[K]>>;
} & {
  on<K extends keyof EventsOf<S> & string>(event: K, listener: (data: EventsOf<S>[K]) => void): () => Promise<void>;
};

/** What `provide` returns: send the service's events, or stop providing it. */
export interface ServiceProvider<S> {
  emit<K extends keyof EventsOf<S> & string>(event: K, data: EventsOf<S>[K], targetPlugin?: string): boolean;
  /** Called now and whenever anyone (a host plugin or a window) starts or stops listening, with the event names someone listens to. Returns a function that stops it. */
  onInterest(listener: (events: (keyof EventsOf<S> & string)[]) => void): () => void;
  dispose(): Promise<void>;
}

export type ServiceErrorCode = "bad-params" | "not-ready" | "no-method" | "no-event" | "peer-gone" | "timeout" | "bad-result" | "failed" | "experimental-required";

export interface ServiceErrorShape {
  code: ServiceErrorCode | (string & {});
  message: string;
  data?: Json;
}

/** One service that is being provided right now, as windows see it in the snapshot. */
export interface ServiceEntry {
  name: string;
  plugin: string;
  methods: string[];
  events: string[];
}

/** `ctx.services` in the host: provide a declared service, or use one by its definition. */
export interface ServicesApi {
  provide<S extends ServiceDefinitionLike>(definition: S, impl: ServiceImpl<S>): ServiceProvider<S>;
  get<S extends ServiceDefinitionLike>(definition: S): ServiceClient<S>;
  list(): ServiceEntry[];
}

export { EXPERIMENTAL_SERVICES, SERVICE_NAME } from "./protocol.mjs";
export declare const MEMBER_NAME: RegExp;
export declare const RESERVED_MEMBERS: readonly ["on", "then", "catch", "finally", "constructor", "toJSON", "toString", "valueOf"];
export declare const DEFAULT_TIMEOUT_MS: 30000;

type Reserved = (typeof RESERVED_MEMBERS)[number];
type Fn = (...args: any[]) => any;

type JsonParams<A> = A extends [] ? true : A extends [(infer P)?] ? (P extends Json | undefined ? true : false) : false;
type JsonResult<R> = [Awaited<R>] extends [Json | void] ? true : false;

export type MethodTable<M> = {
  [K in keyof M]: K extends Reserved
    ? never
    : M[K] extends (...args: infer A) => infer R
      ? JsonParams<A> extends true
        ? JsonResult<R> extends true
          ? M[K]
          : (...args: A) => Json
        : (params?: Json) => R
      : Fn;
};

export type EventTable<E> = { [K in keyof E]: K extends Reserved ? never : E[K] extends Json ? E[K] : Json };

export type ProgressTable<M, P> = { [K in keyof P]: K extends keyof M ? (P[K] extends Json ? P[K] : Json) : never };

export interface ServiceDefinition<M = any, E = any, P = any> extends ServiceDefinitionLike<M, E, P> {
  readonly base: string;
  readonly version: number;
}

export interface ServiceSpec<M, E, P> {
  methods: { [K in keyof M]-?: K extends keyof P ? { timeoutMs?: number; progress: true } : true | { timeoutMs?: number } };
  events?: { [K in keyof E]-?: true | EventOptions };
}

export declare function defineService<M extends MethodTable<M>, E extends EventTable<E> = {}, P extends ProgressTable<M, P> = {}>(
  name: string,
  spec: ServiceSpec<M, E, P>,
): ServiceDefinition<M, E, P>;

export declare function isServiceDefinition(value: unknown): value is ServiceDefinition;

export type CommandItem = {
  pluginId: string;
  pluginName: Record<string, string> | null;
  id: string;
  title: Record<string, string>;
  defaultKeybinding: string | null;
  keybinding: string | null;
  active: boolean;
  conflicts: string[];
  /** Menus that list this command, as its manifest declares (`fuyu.commands[].menus`): `island` is the island's right-click menu, `tray` the tray card. */
  menus?: ("island" | "tray")[];
  /** `"view"` (from Fuyu 0.3.17-beta.6): the quick panel opens the command's view with `view` instead of calling `run`. */
  mode?: "run" | "view";
  /** Listed when nothing else matches, with what the user typed. */
  fallback?: boolean;
  keywords?: string[];
  /** From Fuyu 0.3.18: the file handlers of this command (`fuyu.fileHandlers[]` in the manifest). The island offers them for files that are dropped on it or opened from the system. */
  fileHandlers?: { id: string; title: Record<string, string>; extensions: string[]; multiple: boolean }[];
};

export type CommandsMethods = {
  list(): { items: CommandItem[] };
  run(params: { plugin: string; command: string; args?: Json }): Json;
  setKeybinding(params: { plugin: string; command: string; keybinding: string | null }): { items: CommandItem[] };
  /** From Fuyu 0.3.17-beta.6. Opens a `view` command's view, or refreshes the level `viewId` names. */
  view(params: { plugin: string; command: string; args?: Json; query?: string; viewId?: string; locale?: "zh-CN" | "en" }): { viewId: string; view: CommandView };
  /** From Fuyu 0.3.17-beta.6. Runs an action of a view that is on screen. */
  action(params: {
    plugin: string;
    command: string;
    viewId: string;
    action: string;
    item?: { id: string; section: string | null } | null;
    values?: Record<string, Json>;
    query?: string;
  }): CommandActionResult;
  /** From Fuyu 0.3.17-beta.6. The level is gone (popped or the panel closed); the plugin's provider is aborted. */
  closeView(params: { viewId: string }): { closed: boolean };
};

export type CommandsEvents = {
  changed: { items: CommandItem[] };
  /** From Fuyu 0.3.17-beta.6: `ctx.commands.update` changed a view on screen. */
  viewUpdated: { viewId: string; patch: CommandViewPatch };
};

export declare const commandsV1: ServiceDefinition<CommandsMethods, CommandsEvents, {}>;

export type PluginConfigFieldSchema = {
  type: "boolean" | "string" | "number" | "integer" | "array" | "object";
  title?: string | Record<string, string>;
  description?: string | Record<string, string>;
  default?: Json;
  enum?: Array<string | number>;
  /** From 0.3.17-beta.6: what each enum value shows, keyed by the value: a string or `{ "zh-CN": "…", en: "…" }`. */
  enumTitles?: Record<string, string | Record<string, string>>;
  minimum?: number;
  maximum?: number;
  /**
   * From 0.3.17-beta.6, `type: "string"` only. `"secret"` keeps the value in the system credential store under
   * secrets/v1 name `config.<key>`: it never comes back in `values`, the host part reads it with secrets/v1.
   * `"file"` / `"folder"` let the user pick a path with the system dialog. `"multiline"` shows a text area.
   */
  format?: "secret" | "file" | "folder" | "multiline";
  /**
   * From 0.4.1-beta.1, top-level fields only: the value belongs to this computer. Profiles and sync leave it out and list
   * the field as one to set again. Fields with `format` `"file"` or `"folder"` are always treated this way.
   */
  localOnly?: boolean;
  /** From 0.3.17-beta.6, `type: "array"`: each item; an item with `enum` shows as a set of check boxes. Items are strings, numbers or one-level objects. */
  items?: PluginConfigFieldSchema;
  minItems?: number;
  maxItems?: number;
  /** From 0.3.17-beta.6, `type: "object"` (and object items): its fields, one level of boolean, string, number or integer. */
  properties?: Record<string, PluginConfigFieldSchema>;
  /** From 0.3.17-beta.6, top-level fields only: show this field only while each named field has that value (or one of the listed values). */
  when?: Record<string, Json>;
};

export type PluginConfigPropertySchema = PluginConfigFieldSchema;

export type PluginConfigSchema = {
  type?: "object";
  properties?: Record<string, PluginConfigPropertySchema>;
  [key: string]: Json | undefined;
};

export type PluginConfigValues = Record<string, Json>;

export type PluginConfigEntry = {
  id: string;
  schema: PluginConfigSchema | null;
  values: PluginConfigValues;
  defaults: PluginConfigValues;
  /** From 0.3.17-beta.6: which `format: "secret"` fields have a stored value; the values never come back. */
  secrets?: Record<string, boolean>;
  /** From 0.4.1-beta.1, Fuyu's own windows only: this computer keeps at least one secrets/v1 value for the plugin, or that could not be checked. */
  hasSecrets?: boolean;
  /** Keys stored in `config.json` that do not match the current schema (preserved for upgrade migration). */
  ignoredKeys?: string[];
};

export type PluginConfigRaw = {
  id: string;
  raw: PluginConfigValues;
  ignoredKeys: string[];
};

export type PluginConfigMethods = {
  /** From 0.4.2-beta.1 `unreadable` names the plugins whose `config.json` could not be read; they are left out of `items`. */
  list(): { items: PluginConfigEntry[]; unreadable?: string[] };
  get(params: { id: string }): PluginConfigEntry;
  set(params: { id: string; values: PluginConfigValues; clearKeys?: string[] }): PluginConfigEntry;
  reset(params: { id: string }): PluginConfigEntry;
  /** From 0.3.17-beta.6, Fuyu's own windows only: stores (or with `value: null` removes) the secret field `key`. */
  setSecret?(params: { id: string; key: string; value: string | null }): PluginConfigEntry;
  /** Reads unfiltered `config.json` and ignored keys for upgrade migration; a plugin can only read its own. */
  readRaw?(params: { id: string }): PluginConfigRaw;
};

export type PluginConfigEvents = {
  changed: { id: string; values: PluginConfigValues };
};

export declare const pluginConfigV1: ServiceDefinition<PluginConfigMethods, PluginConfigEvents, {}>;

/** From 0.3.17-beta.6: what a plugin keeps in `ctx.storage`, at most 32 KB of JSON per plugin. */
export type PluginStorageValues = Record<string, Json>;

export type PluginStorageItem = {
  id: string;
  values: PluginStorageValues;
  schemaVersion?: number;
};

export type PluginStorageReplaceResult = {
  id: string;
  values: PluginStorageValues;
  schemaVersion?: number;
  rejected?: boolean;
  reason?: "schema-version-downgrade";
};

/**
 * From 0.3.17-beta.6: the plugins' `ctx.storage`, which Fuyu syncs across devices with the settings. A plugin reaches
 * only its own (`get`); `list` and `replace` are for the host and Fuyu's own windows.
 */
export type PluginStorageMethods = {
  /** From 0.4.2-beta.1 `unreadable` names the plugins whose `storage.json` could not be read or is damaged with no good copy; they are left out of `items`, which does not mean the data was deleted. */
  list(): { items: PluginStorageItem[]; unreadable?: string[] };
  get(params: { id: string }): PluginStorageItem;
  /** Fuyu's own windows only: puts in what sync brought; fails with `too-large` past 32 KB. Refuses downgrade when local `schemaVersion > 0` and remote `< local` unless `force: true`. */
  replace(params: { id: string; values: PluginStorageValues; schemaVersion?: number; force?: boolean }): PluginStorageReplaceResult;
};

export type PluginStorageEvents = {
  changed: { id: string; origin: "plugin" | "sync" };
};

export declare const pluginStorageV1: ServiceDefinition<PluginStorageMethods, PluginStorageEvents, {}>;

/**
 * The calling plugin's own secrets, kept in the system credential store (Windows Credential Manager, macOS Keychain).
 * Only a plugin's host part may call it; a call from a window is refused with `forbidden`.
 * Each plugin sees only its own entries. A name is 1-64 letters, digits, `.`, `_` or `-`; a value is 1-8192 characters; a plugin keeps at most 32.
 */
export type SecretsMethods = {
  /** The names this plugin has stored, sorted. */
  list(): { names: string[] };
  /** The stored value, or `null` when there is none. Keep it in memory only: never log it or hand it to a window. */
  get(params: { name: string }): { value: string | null };
  /** Stores or replaces a value. Fails with `too-many` past 32 names. */
  set(params: { name: string; value: string }): { names: string[] };
  /** Deletes a value; deleting one that is not there is fine. */
  remove(params: { name: string }): { names: string[] };
};

export declare const secretsV1: ServiceDefinition<SecretsMethods, {}, {}>;

/**
 * `accounts/v1`: OAuth 2.0 sign-in for a plugin's host part. List the provider's hosts and the API hosts in
 * `fuyu.network`. It has not been tried against a real provider's accounts yet; please report what breaks.
 */
/** Where an OAuth 2.0 provider signs users in. Both hosts must be listed in `fuyu.network`. */
export interface OAuthProvider {
  authorizeUrl: string;
  /** The provider's token endpoint, where the code is exchanged and the sign-in renewed. */
  exchangeUrl: string;
  clientId: string;
  scopes?: string[];
  /** Extra query parameters for the authorization page, such as `{ prompt: "consent" }`. */
  extraParams?: Record<string, string>;
}

export interface AccountStatus {
  /** The name the plugin gave this sign-in; `"default"` when it gave none. */
  account: string;
  signedIn: boolean;
  /** Milliseconds since the epoch when the current sign-in needs renewing, or null when unknown. */
  expiresAt: number | null;
  scopes: string[];
}

export interface AccountRequest {
  account?: string;
  /** An https address on a host listed in `fuyu.network`. */
  url: string;
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  /** Any `Authorization` header here is replaced by the account's. */
  headers?: Record<string, string>;
  body?: string;
}

export interface AccountResponse {
  status: number;
  contentType: string | null;
  body: string;
}

export type AccountsMethods = {
  /**
   * Opens the system browser on the provider's sign-in page (authorization code flow with PKCE and
   * `state`) and waits up to five minutes for the answer on a one-shot loopback port. What the
   * provider hands back stays in the app's credential store; it never reaches the plugin.
   */
  signIn(params: { provider: OAuthProvider; account?: string }): AccountStatus;
  status(params?: { account?: string }): AccountStatus;
  /**
   * Sends a request as the signed-in account: the app adds the authorization, renewing the sign-in
   * first when it runs out within two minutes. Fails with the code `expired` when it cannot renew
   * (ask the user to sign in again) and `signed-out` when there is no sign-in.
   */
  request(params: AccountRequest): AccountResponse;
  /** Forgets the account's sign-in. */
  signOut(params?: { account?: string }): AccountStatus;
};

export declare const SIGN_IN_TIMEOUT_SECONDS: number;
export declare const REFRESH_BEFORE_SECONDS: number;
/**
 * From 0.3.17-beta.6. `changed` reaches only the plugin that owns the account, never its window or another
 * plugin: `signed-in` after `signIn`, `signed-out` after `signOut`, `expired` once when a request could not renew
 * the sign-in (it stays signed in until the user signs in again or out).
 */
export type AccountsEvents = {
  changed: { account: string; signedIn: boolean; reason: "signed-in" | "signed-out" | "expired" };
};

export declare const accountsV1: ServiceDefinition<AccountsMethods, AccountsEvents, {}>;

export type BiometricsKind = "touch-id" | "face-id" | "optic-id";

export type BiometricsFailureCode = "cancelled" | "unavailable" | "not-enrolled" | "lockout" | "failed";

export interface BiometricsPermissions {
  declared: boolean;
  granted: boolean;
}

export interface BiometricsAvailability {
  available: boolean;
  kind: BiometricsKind | null;
  label: string | null;
  devicePasscodeFallback: boolean;
}

export interface BiometricsResult {
  verified: boolean;
  error: BiometricsFailureCode | null;
}

export type BiometricsMethods = {
  /** Check whether `"biometrics:authenticate"` is declared in `fuyu.permissions` and granted by the user in plugin details. */
  permissions(): BiometricsPermissions;
  /** Probe whether native biometric authentication is available on this device (macOS Touch ID / Face ID / Optic ID; false on Windows). */
  available(): BiometricsAvailability;
  /**
   * Prompt for native biometric verification (`Plugin <id> (<display name>): <reason>`). Requires `"biometrics:authenticate"` in
   * `fuyu.permissions` and an explicit user grant in plugin details. Revocation invalidates an outstanding request.
   * Use a reason of 1–120 characters. A rate-limited call reports the remaining delay in `error.data.retryAfterMs`.
   */
  authenticate(params: { reason: string; allowDevicePasscode?: boolean }): BiometricsResult;
};

export declare const BIOMETRICS_TIMEOUT_SECONDS: number;
export declare const biometricsV1: ServiceDefinition<BiometricsMethods, {}, {}>;

export type PluginWindowRules = {
  disallowAlwaysOnTop: boolean;
  disallowClickThrough: boolean;
  hideAll: boolean;
};

export type PluginWindowState = {
  pluginId: string;
  id: string;
  title: string;
  kind: string;
  layer: "normal" | "desktop";
  /** Stored logical width in Fuyu's logical display space; unaffected by OS DPI changes on Windows. */
  width: number;
  /** Stored logical height in Fuyu's logical display space; unaffected by OS DPI changes on Windows. */
  height: number;
  /** Logical X coordinate in Fuyu's stitched display space (`physical / scaleFactor` on single/uniform-scale setups and macOS). */
  x: number | null;
  /** Logical Y coordinate in Fuyu's stitched display space (`physical / scaleFactor` on single/uniform-scale setups and macOS). */
  y: number | null;
  alwaysOnTop: boolean;
  clickThrough: boolean;
  resizable: boolean;
  /** The plugin's logical visibility (stays `true` even while `suppressed` is `true`). */
  visible: boolean;
  /**
   * Read-only: `true` when this `layer: "desktop"` window is logically visible (`visible: true`)
   * but hidden because the user explicitly turned off Desktop Widgets in Settings → General →
   * What shows on the desktop → Desktop Widgets (or disabled the built-in Desktop Widgets feature).
   * Omitted when not suppressed.
   */
  readonly suppressed?: boolean;
};

export type PluginWindowsMethods = {
  getRules(params: { id: string }): PluginWindowRules;
  setRules(params: { id: string; disallowAlwaysOnTop?: boolean; disallowClickThrough?: boolean; hideAll?: boolean }): PluginWindowRules;
  list(params?: { id?: string }): { items: PluginWindowState[] };
};

export type PluginWindowsEvents = {
  changed: { plugin: string; items: PluginWindowState[]; rules?: { id: string } & PluginWindowRules };
};

export declare const pluginWindowsV1: ServiceDefinition<PluginWindowsMethods, PluginWindowsEvents, {}>;
