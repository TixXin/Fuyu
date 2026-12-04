import { scenarioNames } from "../console/scenarios.mjs";
import { MATRIX_LOCALES, MATRIX_SIZES, MATRIX_THEMES } from "../shots/matrix.mjs";
import { RELOAD_WAIT_LIMIT, RELOAD_WAIT_MS } from "./reload.mjs";

export const LOG_KINDS = Object.freeze(["log", "error", "status", "diagnosis", "reload", "perf", "call"]);
export const LOG_LINES_LIMIT = 500;
export const DIAG_LOCALES = Object.freeze(["en", "zh-CN"]);

const READ_ONLY = Object.freeze({ readOnlyHint: true, openWorldHint: false });
const LOCAL = Object.freeze({ readOnlyHint: false, destructiveHint: false, openWorldHint: false });
const SERVICE = { type: "string", description: 'A service name with its version, such as "timers/v1" or "ann.weather/v1".' };

export const DEV_TOOLS = Object.freeze([
  {
    name: "reload",
    description:
      "Build the plugin from its source, register it in Fuyu as a development plugin if it is not, have Fuyu load the new build, and wait until it runs or fails. Returns the state, the problems keeping it from running (each with a fix) and the log lines written meanwhile. Call it after every change to the code. Needs Fuyu running. CLI: fuyu-plugin reload.",
    inputSchema: {
      type: "object",
      properties: {
        build: { type: "boolean", description: "Build from source first (default true); false reloads the last build as it is." },
        timeoutMs: { type: "integer", minimum: 1000, maximum: RELOAD_WAIT_LIMIT, description: `How long to wait for the plugin to run or fail (default ${RELOAD_WAIT_MS}).` },
      },
    },
    annotations: LOCAL,
  },
  {
    name: "logs",
    description:
      "Recent lines of the development log Fuyu writes for this plugin, oldest first: console output and uncaught errors from its host code and windows, state changes, why it is not running (diag lines), slow code (perf), reloads, and its service calls (only when kinds includes call). Pass the returned now as since to read only what came after. Works without Fuyu running (the lines are then from its last run). CLI: fuyu-plugin logs --json.",
    inputSchema: {
      type: "object",
      properties: {
        lines: { type: "integer", minimum: 1, maximum: LOG_LINES_LIMIT, description: "How many of the most recent lines (default 50)." },
        kinds: { type: "array", items: { type: "string", enum: LOG_KINDS }, description: "Only these kinds of lines (default all but call)." },
        level: { type: "string", enum: ["warn", "error"], description: "Only lines of this level or worse." },
        since: { type: "integer", minimum: 0, description: "Only lines written at or after this time, in milliseconds since 1970 (now from an earlier answer)." },
        json: { type: "boolean", description: "Return the records as JSON objects instead of text lines." },
      },
    },
    annotations: READ_ONLY,
  },
  {
    name: "diag",
    description:
      "Whether the plugin runs in Fuyu now and, if not, why: its state, each problem with a fix and a docs link, the services it uses with their providers, and the plugins that use it. Needs Fuyu running with the plugin registered (reload registers it). CLI: fuyu-plugin diag --json.",
    inputSchema: {
      type: "object",
      properties: { locale: { type: "string", enum: DIAG_LOCALES, description: "Language of the problems and fixes (default en)." } },
    },
    annotations: READ_ONLY,
  },
  {
    name: "shots",
    description:
      "Screenshot the plugin's island page, collapsed item and settings sections in a headless Chrome or Edge, fed with the sample data in shots/sample.ts: this is the UI code running on sample data, not the live Fuyu window. Without filters it takes every theme, language and width (8 PNGs in build/shots-matrix/). Returns the file paths; inline: true also returns the images. CLI: fuyu-plugin shots --matrix.",
    inputSchema: {
      type: "object",
      properties: {
        theme: { type: "string", enum: MATRIX_THEMES, description: "Only this theme." },
        locale: { type: "string", enum: MATRIX_LOCALES, description: "Only this language." },
        size: { type: "string", enum: MATRIX_SIZES, description: "Only this width of the island." },
        inline: { type: "boolean", description: "Also return the images themselves (default false: paths only)." },
      },
    },
    annotations: LOCAL,
  },
  {
    name: "call",
    description:
      "Call a Fuyu service method as this plugin, with its permissions, and return { ok, result | error, ms }: what its own call would get. Needs Fuyu running with the plugin registered. CLI: fuyu-plugin call <service>.<method> --json <params>.",
    inputSchema: {
      type: "object",
      required: ["service", "method"],
      properties: {
        service: SERVICE,
        method: { type: "string", description: 'The method name, such as "list".' },
        params: { description: "The method's parameters, any JSON value." },
        timeoutMs: { type: "integer", minimum: 1, description: "Give up sooner than the method's own limit." },
      },
    },
    annotations: { ...LOCAL, openWorldHint: true },
  },
  {
    name: "emit",
    description:
      'Send a service event to this plugin\'s host code only, as if the service had emitted it, such as service "timers/v1", event "due". Returns how many of its listeners got it, and what it listens to. Needs Fuyu running. CLI: fuyu-plugin emit <service>.<event> --data <json>.',
    inputSchema: {
      type: "object",
      required: ["service", "event"],
      properties: {
        service: SERVICE,
        event: { type: "string", description: 'The event name, such as "changed".' },
        data: { description: "The event's data, any JSON value (default {})." },
      },
    },
    annotations: LOCAL,
  },
  {
    name: "trigger",
    description:
      "Send this plugin an event Fuyu itself sends, with realistic sample data: an agent session changing, the screen locking, a timer due, a notice button pressed and more. Leave out scenario to list the scenarios, what each sends and which ones the plugin listens to. Needs Fuyu running. CLI: fuyu-plugin trigger <scenario> --set path=value.",
    inputSchema: {
      type: "object",
      properties: {
        scenario: { type: "string", enum: scenarioNames(), description: "The scenario to send; leave it out to list them." },
        set: { type: "object", additionalProperties: true, description: 'Fields of the data to change, by dotted path, such as { "timer.durationMs": 5000 }.' },
      },
    },
    annotations: LOCAL,
  },
  {
    name: "data",
    description:
      "What Fuyu keeps for this plugin: the files in its data folder (size, time changed), its saved settings (config.json) and the names of its secrets, never their values. Works without Fuyu running. CLI: fuyu-plugin data --json.",
    inputSchema: { type: "object", properties: {} },
    annotations: READ_ONLY,
  },
  {
    name: "reset_data",
    description:
      "Delete this plugin's data folder and saved settings, and have Fuyu start it again with fresh data; its secrets are kept. This cannot be undone: call it only when the user asked for it, with confirm: true. Development plugins only. CLI: fuyu-plugin data --reset.",
    inputSchema: {
      type: "object",
      required: ["confirm"],
      properties: { confirm: { type: "boolean", const: true, description: "Must be true: the user asked to delete the plugin's data." } },
    },
    annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
  },
]);
