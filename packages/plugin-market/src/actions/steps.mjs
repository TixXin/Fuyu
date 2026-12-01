import { isObject, isText, parseName } from "../fields.mjs";
import { checkBoolean, checkFixed, checkInteger, checkJsonTemplate, checkLocalTemplate, checkTemplate } from "./context.mjs";
import { hasTemplate } from "./template.mjs";
import { checkJsonPath, checkTransform } from "./transform.mjs";
import { OPEN_SCHEMES, WEB_SCHEMES, urlTarget } from "./urls.mjs";

export const HTTP_METHODS = Object.freeze(["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"]);
export const AI_TASKS = Object.freeze(["summarize", "polish", "grammar", "translate"]);
export const SHOW_ACTIONS = Object.freeze(["copy", "paste", "todo"]);
export const MAX_HTTP_TIMEOUT_MS = 30000;
export const MAX_RUN_TIMEOUT_MS = 60000;
export const MAX_HEADERS = 32;
export const MAX_RUN_ARGS = 64;
export const RESERVED_PLUGINS = Object.freeze(["actions"]);

const HEADER_NAME = /^[A-Za-z0-9!#$%&'*+.^_`|~-]{1,64}$/;
const FORBIDDEN_HEADERS = ["host", "content-length", "transfer-encoding", "connection", "cookie"];
const BUILTIN_PLUGIN = /^[a-z][a-z0-9-]{0,63}$/;
const COMMAND_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$/;
const DATE = /^\d{4}-\d{2}-\d{2}$/;

function optional(step, key, check) {
  if (step[key] !== undefined) check(step[key]);
}

function checkUrl(context, scope, value, path, schemes) {
  checkTemplate(context, scope, value, path);
  if (typeof value !== "string") return;
  const target = urlTarget(value, schemes);
  if (target.error) context.error(path, target.error);
}

function checkHeaders(context, scope, headers, path) {
  if (!context.check(isObject(headers) && Object.keys(headers).length <= MAX_HEADERS, path, `must map at most ${MAX_HEADERS} header names to text`)) return;
  for (const [name, value] of Object.entries(headers)) {
    const at = `${path}.${name}`;
    if (!context.check(HEADER_NAME.test(name), at, "is not a valid header name")) continue;
    if (!context.check(!FORBIDDEN_HEADERS.includes(name.toLowerCase()), at, "is set by Fuyu and cannot be written here")) continue;
    if (typeof value === "string") context.check(!/[\r\n]/.test(value), at, "must be one line");
    checkTemplate(context, scope, value, at, { secret: true });
  }
}

function checkHttp(context, scope, step, path) {
  const method = step.method;
  context.check(HTTP_METHODS.includes(method), `${path}.method`, `must be one of ${HTTP_METHODS.join(", ")}`);
  checkUrl(context, scope, step.url, `${path}.url`, WEB_SCHEMES);
  optional(step, "headers", (value) => checkHeaders(context, scope, value, `${path}.headers`));
  const hasBody = step.body !== undefined || step.json !== undefined;
  context.check(!(step.body !== undefined && step.json !== undefined), `${path}.json`, "write either body or json, not both");
  if (hasBody) context.check(method !== "GET" && method !== "HEAD", `${path}.${step.body !== undefined ? "body" : "json"}`, `a ${method} request has no body`);
  optional(step, "body", (value) => checkTemplate(context, scope, value, `${path}.body`, { secret: true }));
  optional(step, "json", (value) => checkJsonTemplate(context, scope, value, `${path}.json`, { secret: true }));
  optional(step, "pick", (value) => checkJsonPath(context, value, `${path}.pick`));
  optional(step, "timeoutMs", (value) => checkInteger(context, value, `${path}.timeoutMs`, 1, MAX_HTTP_TIMEOUT_MS));
}

function checkAi(context, scope, step, path) {
  checkTemplate(context, scope, step.text, `${path}.text`);
  const both = step.task !== undefined && step.prompt !== undefined;
  const neither = step.task === undefined && step.prompt === undefined;
  if (!context.check(!both && !neither, `${path}.task`, "write either task or prompt")) return;
  optional(step, "task", (value) => context.check(AI_TASKS.includes(value), `${path}.task`, `must be one of ${AI_TASKS.join(", ")}`));
  optional(step, "prompt", (value) => context.check(isText(value), `${path}.prompt`, "must not be empty") && checkTemplate(context, scope, value, `${path}.prompt`));
}

function checkCommand(context, scope, step, path) {
  const plugin = step.plugin;
  if (checkFixed(context, plugin, `${path}.plugin`, "a plugin id")) {
    const valid = parseName(plugin) !== null || BUILTIN_PLUGIN.test(plugin);
    if (context.check(valid, `${path}.plugin`, "must be a built-in plugin id or @<scope>/<name>")) {
      context.check(!RESERVED_PLUGINS.includes(plugin), `${path}.plugin`, "an action cannot run the actions plugin's own commands");
    }
  }
  if (checkFixed(context, step.command, `${path}.command`, "a command id")) context.check(COMMAND_ID.test(step.command), `${path}.command`, "is not a valid command id");
  optional(step, "args", (value) => checkJsonTemplate(context, scope, value, `${path}.args`));
}

function checkRun(context, scope, step, path) {
  if (checkFixed(context, step.program, `${path}.program`, "the program to run")) context.check(!/[\r\n\0]/.test(step.program), `${path}.program`, "must be one line");
  const args = step.args;
  if (context.check(Array.isArray(args) && args.length <= MAX_RUN_ARGS, `${path}.args`, `must be a list of at most ${MAX_RUN_ARGS} arguments`)) {
    args.forEach((arg, i) => {
      if (typeof arg === "string") context.check(!arg.includes("\0"), `${path}.args[${i}]`, "must not contain a NUL character");
      checkTemplate(context, scope, arg, `${path}.args[${i}]`);
    });
  }
  optional(step, "cwd", (value) => checkFixed(context, value, `${path}.cwd`, "a folder"));
  optional(step, "stdin", (value) => checkTemplate(context, scope, value, `${path}.stdin`));
  optional(step, "timeoutMs", (value) => checkInteger(context, value, `${path}.timeoutMs`, 1, MAX_RUN_TIMEOUT_MS));
}

function checkTodo(context, scope, step, path) {
  checkTemplate(context, scope, step.title, `${path}.title`);
  optional(step, "date", (value) => {
    checkTemplate(context, scope, value, `${path}.date`);
    if (typeof value === "string" && !hasTemplate(value)) context.check(DATE.test(value), `${path}.date`, "must be YYYY-MM-DD");
  });
  optional(step, "project", (value) => checkTemplate(context, scope, value, `${path}.project`));
  optional(step, "note", (value) => checkTemplate(context, scope, value, `${path}.note`));
}

function checkShow(context, scope, step, path) {
  checkLocalTemplate(context, scope, step.text, `${path}.text`);
  optional(step, "actions", (value) => {
    const ok = Array.isArray(value) && value.every((item) => SHOW_ACTIONS.includes(item)) && new Set(value).size === value.length;
    context.check(ok, `${path}.actions`, `must list some of ${SHOW_ACTIONS.join(", ")}, each once`);
  });
}

const text = (key) => (context, scope, step, path) => checkTemplate(context, scope, step[key], `${path}.${key}`);

export const STEPS = Object.freeze({
  transform: { risk: "none", output: true, check: checkTransform },
  show: { risk: "none", output: false, fields: ["text", "actions"], check: checkShow },
  copy: { risk: "none", output: false, fields: ["text"], check: text("text") },
  paste: {
    risk: "low",
    output: false,
    fields: ["text", "enter"],
    check: (context, scope, step, path) => {
      checkTemplate(context, scope, step.text, `${path}.text`);
      optional(step, "enter", (value) => checkBoolean(context, value, `${path}.enter`));
    },
  },
  openUrl: { risk: "low", output: false, fields: ["url"], check: (context, scope, step, path) => checkUrl(context, scope, step.url, `${path}.url`, OPEN_SCHEMES) },
  todo: { risk: "low", output: true, fields: ["title", "date", "project", "note"], check: checkTodo },
  note: { risk: "low", output: false, fields: ["append"], check: text("append") },
  http: { risk: "medium", output: true, fields: ["method", "url", "headers", "body", "json", "pick", "timeoutMs"], check: checkHttp },
  ai: { risk: "medium", output: true, fields: ["task", "prompt", "text"], check: checkAi },
  command: { risk: "medium", output: true, fields: ["plugin", "command", "args"], check: checkCommand },
  run: { risk: "high", output: true, fields: ["program", "args", "cwd", "stdin", "timeoutMs"], check: checkRun },
});

export const STEP_TYPES = Object.freeze(Object.keys(STEPS));

export function checkStep(context, scope, step, path) {
  if (!context.check(isObject(step), path, "must be an object")) return null;
  const spec = Object.hasOwn(STEPS, step.type) ? STEPS[step.type] : null;
  if (!context.check(spec !== null, `${path}.type`, `must be one of ${STEP_TYPES.join(", ")}`)) return null;
  const returned = spec.check(context, scope, step, path);
  context.unknown(step, ["id", "type", ...(Array.isArray(returned) ? returned : spec.fields)], path);
  return spec;
}
