import { isObject, isText, parseName } from "../fields.mjs";
import { checkBoolean, checkFixed, checkInteger, checkJsonTemplate, checkLocalTemplate, checkRegex, checkTemplate } from "./context.mjs";
import { hasTemplate, NAME } from "./template.mjs";
import { checkJsonPath, checkTransform } from "./transform.mjs";
import { OPEN_SCHEMES, WEB_SCHEMES, urlTarget } from "./urls.mjs";

export const HTTP_METHODS = Object.freeze(["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"]);
export const AI_TASKS = Object.freeze(["summarize", "polish", "grammar", "translate"]);
export const SHOW_ACTIONS = Object.freeze(["copy", "paste", "todo"]);
export const MAX_HTTP_TIMEOUT_MS = 30000;
export const MAX_RUN_TIMEOUT_MS = 60000;
export const MAX_HEADERS = 32;
export const MAX_RUN_ARGS = 64;
export const MAX_BRANCH_DEPTH = 3;
export const MAX_INTENT_PATHS = 64;
export const RESERVED_PLUGINS = Object.freeze(["actions"]);
export const BRANCH_CONDITIONS = Object.freeze(["contains", "equals", "matches", "kind", "exists", "notEmpty"]);
export const HIGH_RISK_SERVICES = Object.freeze([
  "secrets/v1",
  "accounts/v1",
  "input/v1",
  "computer-control/v1",
  "system-control/v1",
  "approvals/v1",
  "capture/v1",
  "drag/v1",
  "mcp.client/v1",
]);

const HEADER_NAME = /^[A-Za-z0-9!#$%&'*+.^_`|~-]{1,64}$/;
const FORBIDDEN_HEADERS = ["host", "content-length", "transfer-encoding", "connection", "cookie"];
const BUILTIN_PLUGIN = /^[a-z][a-z0-9-]{0,63}$/;
const COMMAND_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$/;
const SERVICE_NAME_RE = /^[a-z][a-z0-9-]*(?:\.[a-z][a-z0-9-]*)*\/v[1-9][0-9]{0,3}$/;
const SERVICE_METHOD_RE = /^[a-z][A-Za-z0-9]{0,63}$/;
const SEMANTIC_TYPE_RE = /^(?:text\/plain|text\/markdown|url|file|files|image|json|json\/[a-z][a-z0-9._-]{0,63})$/;
const DATE = /^\d{4}-\d{2}-\d{2}$/;

function optional(step, key, check) {
  if (step[key] !== undefined) check(step[key]);
}

function checkInputRef(context, scope, value, path) {
  if (!context.check(typeof value === "string" && value !== "", path, 'must be "input", "prev", or "steps.<id>"')) return false;
  if (value === "input") return context.check(scope.input, path, 'references "input", but accepts.input is "none"');
  if (value === "prev") return context.check(scope.prev, path, '"prev" needs an earlier step with an output');
  if (value.startsWith("steps.")) {
    const id = value.slice(6);
    if (!NAME.test(id)) return context.check(false, path, 'must be "input", "prev", or "steps.<id>"');
    if (!scope.steps.has(id)) return context.check(false, path, `steps.${id} must name an earlier step's id`);
    return context.check(scope.steps.get(id), path, `step "${id}" has no output`);
  }
  return context.check(false, path, 'must be "input", "prev", or "steps.<id>"');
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
  optional(step, "inputFrom", (value) => checkInputRef(context, scope, value, `${path}.inputFrom`));
}

function checkService(context, scope, step, path) {
  if (checkFixed(context, step.service, `${path}.service`, "a service name")) {
    context.check(SERVICE_NAME_RE.test(step.service), `${path}.service`, 'must be a service name such as "timers/v1" or "scope.name/v1"');
  }
  if (checkFixed(context, step.method, `${path}.method`, "a method name")) {
    context.check(SERVICE_METHOD_RE.test(step.method), `${path}.method`, "is not a valid method name");
  }
  optional(step, "params", (value) => checkJsonTemplate(context, scope, value, `${path}.params`));
  optional(step, "inputFrom", (value) => checkInputRef(context, scope, value, `${path}.inputFrom`));
  optional(step, "pick", (value) => checkJsonPath(context, value, `${path}.pick`));
  optional(step, "timeoutMs", (value) => checkInteger(context, value, `${path}.timeoutMs`, 1, MAX_HTTP_TIMEOUT_MS));
}

function checkIntent(context, scope, step, path) {
  optional(step, "payloadType", (value) => {
    if (checkFixed(context, value, `${path}.payloadType`, "a semantic payload type")) {
      context.check(SEMANTIC_TYPE_RE.test(value), `${path}.payloadType`, "must be a valid semantic payload type");
    }
  });
  const hasPlugin = step.plugin !== undefined;
  const hasCommand = step.command !== undefined;
  if (hasPlugin || hasCommand) {
    if (checkFixed(context, step.plugin, `${path}.plugin`, "a plugin id")) {
      const valid = parseName(step.plugin) !== null || BUILTIN_PLUGIN.test(step.plugin);
      if (context.check(valid, `${path}.plugin`, "must be a built-in plugin id or @<scope>/<name>")) {
        context.check(!RESERVED_PLUGINS.includes(step.plugin), `${path}.plugin`, "an action cannot dispatch to the actions plugin");
      }
    }
    if (checkFixed(context, step.command, `${path}.command`, "a command id")) {
      context.check(COMMAND_ID.test(step.command), `${path}.command`, "is not a valid command id");
    }
  }
  optional(step, "inputFrom", (value) => checkInputRef(context, scope, value, `${path}.inputFrom`));
  if (step.inputFrom === undefined && step.payloadType === undefined) {
    context.error(`${path}.payloadType`, "write payloadType or inputFrom");
  }
  optional(step, "text", (value) => checkTemplate(context, scope, value, `${path}.text`));
  optional(step, "url", (value) => checkTemplate(context, scope, value, `${path}.url`));
  optional(step, "path", (value) => checkTemplate(context, scope, value, `${path}.path`));
  optional(step, "paths", (value) => {
    if (!context.check(Array.isArray(value) && value.length > 0 && value.length <= MAX_INTENT_PATHS, `${path}.paths`, `must list 1 to ${MAX_INTENT_PATHS} paths`)) return;
    value.forEach((item, index) => checkTemplate(context, scope, item, `${path}.paths[${index}]`));
  });
  optional(step, "data", (value) => checkJsonTemplate(context, scope, value, `${path}.data`));
}

const WHEN_FIELDS = Object.freeze([...Object.keys({ from: 1 }), ...BRANCH_CONDITIONS]);

function checkBranchWhen(context, scope, when, path) {
  if (!context.check(isObject(when), path, "must be a condition object")) return;
  context.unknown(when, WHEN_FIELDS, path);
  if (when.from !== undefined) checkInputRef(context, scope, when.from, `${path}.from`);
  else context.check(scope.prev || scope.input, path, "condition needs an input, an earlier step with an output, or a source reference");
  const present = BRANCH_CONDITIONS.filter((key) => when[key] !== undefined);
  if (!context.check(present.length > 0, path, `must include at least one of ${BRANCH_CONDITIONS.join(", ")}`)) return;
  if (when.contains !== undefined) checkTemplate(context, scope, when.contains, `${path}.contains`);
  if (when.equals !== undefined) {
    if (typeof when.equals === "string") checkTemplate(context, scope, when.equals, `${path}.equals`);
    else context.check(when.equals === null || typeof when.equals === "boolean" || (typeof when.equals === "number" && Number.isFinite(when.equals)), `${path}.equals`, "must be text, number, boolean or null");
  }
  if (when.matches !== undefined) checkRegex(context, when.matches, `${path}.matches`);
  if (when.kind !== undefined) {
    context.check(typeof when.kind === "string" && SEMANTIC_TYPE_RE.test(when.kind), `${path}.kind`, "must be a valid semantic payload type");
  }
  if (when.exists !== undefined) checkBoolean(context, when.exists, `${path}.exists`);
  if (when.notEmpty !== undefined) checkBoolean(context, when.notEmpty, `${path}.notEmpty`);
}

function checkBranch(context, scope, step, path, depth, budget) {
  if (!context.check(depth < MAX_BRANCH_DEPTH, path, `branch steps cannot nest deeper than ${MAX_BRANCH_DEPTH} levels`)) return;
  checkBranchWhen(context, scope, step.when, `${path}.when`);
  const thenScope = { ...scope, steps: new Map(scope.steps) };
  checkStepList(context, thenScope, step.then, `${path}.then`, depth + 1, budget, { required: true });
  if (step.else !== undefined) {
    const elseScope = { ...scope, steps: new Map(scope.steps) };
    checkStepList(context, elseScope, step.else, `${path}.else`, depth + 1, budget, { required: true });
  }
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
  command: { risk: "medium", output: true, fields: ["plugin", "command", "args", "inputFrom"], check: checkCommand },
  run: { risk: "high", output: true, fields: ["program", "args", "cwd", "stdin", "timeoutMs"], check: checkRun },
  branch: { risk: "none", output: true, fields: ["when", "then", "else"], check: checkBranch },
  service: { risk: "medium", output: true, fields: ["service", "method", "params", "inputFrom", "pick", "timeoutMs"], check: checkService },
  intent: { risk: "medium", output: true, fields: ["payloadType", "plugin", "command", "inputFrom", "text", "url", "path", "paths", "data"], check: checkIntent },
});

export const STEP_TYPES = Object.freeze(Object.keys(STEPS));

export function checkStep(context, scope, step, path, depth = 0, budget = null) {
  if (!context.check(isObject(step), path, "must be an object")) return null;
  const spec = Object.hasOwn(STEPS, step.type) ? STEPS[step.type] : null;
  if (!context.check(spec !== null, `${path}.type`, `must be one of ${STEP_TYPES.join(", ")}`)) return null;
  const returned = spec.check(context, scope, step, path, depth, budget);
  context.unknown(step, ["id", "type", ...(Array.isArray(returned) ? returned : spec.fields)], path);
  return spec;
}

export function checkStepList(context, scope, steps, path, depth = 0, budget = { count: 0, max: 20 }, { required = true } = {}) {
  if (!Array.isArray(steps) || (required && steps.length < 1)) {
    context.error(path, `must list 1 to ${budget.max} steps`);
    return;
  }
  if (depth === 0 && steps.length > budget.max) {
    context.error(path, `must list 1 to ${budget.max} steps`);
    return;
  }
  steps.forEach((step, i) => {
    budget.count += 1;
    if (budget.count > budget.max) {
      if (budget.count === budget.max + 1) context.error(path, `must list at most ${budget.max} steps in total`);
      return;
    }
    const at = `${path}[${i}]`;
    const spec = checkStep(context, scope, step, at, depth, budget);
    const id = isObject(step) ? step.id : undefined;
    if (id !== undefined && context.check(typeof id === "string" && NAME.test(id), `${at}.id`, "must be a letter then letters, digits, _ or -, at most 32")) {
      if (context.check(!scope.steps.has(id), `${at}.id`, "is used by an earlier step")) scope.steps.set(id, spec ? spec.output : true);
    }
    if (spec?.output) scope.prev = true;
  });
}
