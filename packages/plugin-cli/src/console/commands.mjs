import { dataDirOf } from "../devlog/commands.mjs";
import { targetOf } from "../diag/command.mjs";
import { askHost } from "./client.mjs";
import { SCENARIOS, scenarioEvent, scenarioNames, scenarioTarget } from "./scenarios.mjs";

const TARGET_HELP = [
  "    --plugin <folder|id> the development plugin (default: the one in this folder)",
  "    --data-dir <folder>  plugin host data directory containing plugins.yml",
];
const TARGET_OPTIONS = { plugin: { type: "string" }, "data-dir": { type: "string" } };

function badArgument(message) {
  return Object.assign(new Error(message), { usage: true });
}

function bad(out, error) {
  if (!error?.usage) throw error;
  out.error(error.message);
  return 2;
}

function pluginOf(values, io) {
  const id = targetOf(values.plugin, io.cwd);
  if (!id) throw badArgument("run this in the plugin's folder, or name the plugin with --plugin <folder|id>");
  return id;
}

function split(text, what, example) {
  const at = typeof text === "string" ? text.lastIndexOf(".") : -1;
  if (at <= 0 || at === text.length - 1) throw badArgument(`name the ${what} as <service>.<${what}>, like ${example}`);
  return [text.slice(0, at), text.slice(at + 1)];
}

function json(text, flag) {
  try {
    return JSON.parse(text);
  } catch (error) {
    throw badArgument(`${flag} is not JSON: ${error.message}`);
  }
}

function plural(count, word) {
  return `${count} ${word}${count === 1 ? "" : "s"}`;
}

function listenedText(listening) {
  const names = listening.services.map((entry) => `${entry.service} ${entry.event}`);
  if (listening.activities > 0) names.push("ctx.activities.onPress");
  return names.length > 0 ? names.join(", ") : "nothing";
}

function sent(answer, target, plugin, out) {
  if (answer.delivered > 0) {
    out.out(`sent ${target} to ${plugin} (${plural(answer.delivered, "listener")})`);
    return 0;
  }
  out.error(`${plugin} does not listen to ${target} in its host code, so nothing was sent; it listens to: ${listenedText(answer.listening)}`);
  return 1;
}

export const CALL_COMMAND = Object.freeze({
  help: [
    "  call <service.method> Call a service as the development plugin and print the answer, as in",
    "                       fuyu-plugin call clipboard/v1.history --json '{\"limit\":3}' (needs Fuyu running)",
    "    --json <params>      the parameters as JSON",
    "    --timeout <ms>       give up sooner than the method's own limit",
    "    --raw                print { ok, result | error, ms } as JSON",
    ...TARGET_HELP,
  ],
  options: { json: { type: "string" }, timeout: { type: "string" }, raw: { type: "boolean" }, ...TARGET_OPTIONS },
  async run({ values, positionals }, io, out) {
    let request;
    try {
      const [service, method] = split(positionals[0], "method", "timers/v1.list");
      const timeoutMs = values.timeout === undefined ? undefined : Number(values.timeout);
      if (timeoutMs !== undefined && (!Number.isInteger(timeoutMs) || timeoutMs < 1)) throw badArgument("--timeout takes a whole number of milliseconds");
      request = { op: "call", plugin: pluginOf(values, io), service, method, ...(values.json === undefined ? {} : { params: json(values.json, "--json") }), ...(timeoutMs ? { timeoutMs } : {}) };
    } catch (error) {
      return bad(out, error);
    }
    const answer = await askHost(dataDirOf(values, io), request, { alive: io.alive });
    if (values.raw) {
      out.out(JSON.stringify(answer, null, 2));
      return answer.ok ? 0 : 1;
    }
    const name = `${request.service}.${request.method}`;
    if (!answer.ok) {
      out.error(`${name} failed after ${answer.ms} ms: ${answer.error.code}: ${answer.error.message}${answer.error.data === undefined ? "" : `\n${JSON.stringify(answer.error.data, null, 2)}`}`);
      return 1;
    }
    out.out(JSON.stringify(answer.result, null, 2));
    io.stderr.write(`${name} answered ${request.plugin} in ${answer.ms} ms\n`);
    return 0;
  },
});

export const EMIT_COMMAND = Object.freeze({
  help: [
    "  emit <service.event> Send a service event to the development plugin's host code only, as in",
    "                       fuyu-plugin emit timers/v1.due --data '{...}' (needs Fuyu running)",
    "    --data <json>        the event's data (default {})",
    ...TARGET_HELP,
  ],
  options: { data: { type: "string" }, ...TARGET_OPTIONS },
  async run({ values, positionals }, io, out) {
    let request;
    try {
      const [service, event] = split(positionals[0], "event", "timers/v1.due");
      request = { op: "emit", plugin: pluginOf(values, io), service, event, data: values.data === undefined ? {} : json(values.data, "--data") };
    } catch (error) {
      return bad(out, error);
    }
    const answer = await askHost(dataDirOf(values, io), request, { alive: io.alive });
    return sent(answer, `${request.service} ${request.event}`, request.plugin, out);
  },
});

async function listScenarios(values, io, out) {
  let listening = null;
  const plugin = targetOf(values.plugin, io.cwd);
  if (plugin) listening = await askHost(dataDirOf(values, io), { op: "listening", plugin }, { alive: io.alive }).catch(() => null);
  const hears = (scenario) => (listening ? (scenario.press ? listening.activities > 0 : listening.services.some((entry) => entry.service === scenario.service && entry.event === scenario.event)) : null);
  const rows = scenarioNames().map((name) => ({ name, target: scenarioTarget(SCENARIOS[name]), about: SCENARIOS[name].about, listening: hears(SCENARIOS[name]) }));
  if (values.json) {
    out.out(JSON.stringify(rows, null, 2));
    return 0;
  }
  const width = Math.max(...rows.map((row) => row.name.length));
  const target = Math.max(...rows.map((row) => row.target.length));
  for (const row of rows) out.out(`${row.listening ? "*" : " "} ${row.name.padEnd(width)}  ${row.target.padEnd(target)}  ${row.about}`);
  out.out(listening ? `* ${plugin} listens to it in its host code` : "start Fuyu with the plugin under fuyu-plugin dev to see which ones it listens to");
  return 0;
}

export const TRIGGER_COMMAND = Object.freeze({
  help: [
    "  trigger <scenario>   Send the development plugin an event Fuyu sends, with sample data: an agent",
    "                       session changing, the screen locking, a timer due, a notice button pressed…",
    "    --list               the scenarios; * marks the ones the plugin listens to",
    "    --set <path=value>   change a field of the data, like --set timer.durationMs=5000 (repeatable)",
    "    --json               with --list, print the list as JSON",
    ...TARGET_HELP,
  ],
  options: { list: { type: "boolean" }, set: { type: "string", multiple: true }, json: { type: "boolean" }, ...TARGET_OPTIONS },
  async run({ values, positionals }, io, out) {
    if (values.list) return listScenarios(values, io, out);
    let request;
    let event;
    try {
      if (!positionals[0]) throw badArgument(`trigger needs a scenario: ${scenarioNames().join(", ")}`);
      const plugin = pluginOf(values, io);
      event = scenarioEvent(positionals[0], { plugin, sets: values.set ?? [] });
      if (!event) throw badArgument(`no scenario ${positionals[0]}; there are ${scenarioNames().join(", ")}`);
      request = event.press ? { op: "press", plugin, ...event.data } : { op: "emit", plugin, service: event.service, event: event.event, data: event.data };
    } catch (error) {
      return bad(out, error);
    }
    for (const path of event.unknown) io.stderr.write(`warning: ${path} is not a field of ${event.name}'s data; it was added\n`);
    const answer = await askHost(dataDirOf(values, io), request, { alive: io.alive });
    const code = sent(answer, scenarioTarget(event), request.plugin, out);
    if (code === 0) out.out(`  data: ${JSON.stringify(event.data)}`);
    return code;
  },
});
