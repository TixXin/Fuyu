import { stepSentences, NOTHING_ELSE } from "./sentences.mjs";
import { STEPS } from "./steps.mjs";
import { templateRefs } from "./template.mjs";
import { urlTarget, OPEN_SCHEMES } from "./urls.mjs";
import { actionKind, inputOf, surfacesOf } from "./validate.mjs";

export const RISK_LEVELS = Object.freeze(["none", "low", "medium", "high"]);

export const STEP_RISKS = Object.freeze(Object.fromEntries(Object.entries(STEPS).map(([type, spec]) => [type, spec.risk])));

const LITERAL_FIELDS = new Set(["id", "type", "op", "pattern", "program", "cwd", "plugin", "command", "method", "pick", "path", "unit"]);
const USER_TEXT = new Set(["input", "params"]);

function stringsIn(value, out = []) {
  if (typeof value === "string") out.push(value);
  else if (Array.isArray(value)) value.forEach((item) => stringsIn(item, out));
  else if (value && typeof value === "object") Object.values(value).forEach((item) => stringsIn(item, out));
  return out;
}

function refsOf(step) {
  return Object.entries(step)
    .filter(([key]) => !LITERAL_FIELDS.has(key))
    .flatMap(([, value]) => stringsIn(value))
    .flatMap(templateRefs);
}

const quoteArg = (arg) => (arg === "" || /[\s"']/.test(arg) ? `"${arg.replace(/"/g, '\\"')}"` : arg);

export function commandLine(program, args) {
  return [program, ...args].map(quoteArg).join(" ");
}

const sorted = (set) => [...set].sort();

export function summarizeAction(doc) {
  let level = 0;
  let prevCarries = false;
  const carried = new Map();
  const domains = new Set();
  const plugins = new Set();
  const secrets = new Set();
  const commands = [];
  const sentences = [];
  let ai = false;
  for (const step of doc.steps) {
    const spec = STEPS[step.type];
    level = Math.max(level, RISK_LEVELS.indexOf(spec.risk));
    const refs = refsOf(step);
    const carries = refs.some((ref) => USER_TEXT.has(ref.kind) || (ref.kind === "prev" && prevCarries) || (ref.kind === "steps" && carried.get(ref.name) === true));
    const stepSecrets = [...new Set(refs.filter((ref) => ref.kind === "secret").map((ref) => ref.name))];
    stepSecrets.forEach((name) => secrets.add(name));
    let host = null;
    let line = null;
    if (step.type === "http" || step.type === "openUrl") {
      host = urlTarget(step.url, OPEN_SCHEMES).host ?? null;
      if (host !== null) domains.add(host);
    }
    if (step.type === "command") plugins.add(step.plugin);
    if (step.type === "ai") ai = true;
    if (step.type === "run") {
      line = commandLine(step.program, step.args);
      commands.push({ program: step.program, args: [...step.args], ...(step.cwd !== undefined ? { cwd: step.cwd } : {}), line });
    }
    for (const sentence of stepSentences(step, { carries, host, line, secrets: stepSecrets })) {
      if (!sentences.some((known) => known["zh-CN"] === sentence["zh-CN"])) sentences.push(sentence);
    }
    if (spec.output) {
      prevCarries = carries;
      if (typeof step.id === "string") carried.set(step.id, carries);
    }
  }
  return {
    id: doc.id,
    kind: actionKind(doc.id),
    risk: RISK_LEVELS[level],
    input: inputOf(doc),
    surfaces: surfacesOf(doc),
    domains: sorted(domains),
    plugins: sorted(plugins),
    ai,
    commands,
    secrets: sorted(secrets),
    sentences: sentences.length > 0 ? sentences : [NOTHING_ELSE],
  };
}
