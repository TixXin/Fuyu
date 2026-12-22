import { createHash } from "node:crypto";
import { commandLine, parseTemplate } from "../../../../../../packages/plugin-market/src/actions/index.mjs";
import { canonical } from "./mirror.mjs";

const RISKY = new Set(["medium", "high"]);

export function pickText(value, lang) {
  if (typeof value === "string") return value;
  if (!value || typeof value !== "object") return "";
  return value[lang] ?? value["zh-CN"] ?? value.en ?? "";
}

function previewTemplate(text, values) {
  return parseTemplate(text)
    .parts.map((part) => {
      if (typeof part === "string") return part;
      if (part.ref.kind === "input") return values.input;
      if (part.ref.kind === "params") return String(values.params[part.ref.name] ?? "");
      return `{{${part.source}}}`;
    })
    .join("");
}

function collectRunSteps(steps, out = []) {
  for (const step of steps ?? []) {
    if (step.type === "run") out.push(step);
    else if (step.type === "branch") {
      collectRunSteps(step.then, out);
      collectRunSteps(step.else, out);
    }
  }
  return out;
}

export function commandPreviews(doc, values) {
  return collectRunSteps(doc.steps).map((step) => commandLine(step.program, step.args.map((arg) => previewTemplate(arg, values))));
}

export function contentPrint(doc) {
  const body = { accepts: doc?.accepts ?? null, params: doc?.params ?? null, steps: doc?.steps ?? null };
  return `sha256:${createHash("sha256").update(canonical(body)).digest("hex")}`;
}

export function confirmReason(summary, trust, print) {
  if (!RISKY.has(summary.risk)) return null;
  if (!trust) return "first";
  const known = (list, have) => list.every((item) => Array.isArray(have) && have.includes(item));
  const services = summary.services ?? [];
  if (!known(summary.domains, trust.domains) || !known(summary.plugins, trust.plugins) || !known(services, trust.services ?? []) || (summary.ai && trust.ai !== true)) return "changed";
  if (typeof print === "string" && Object.hasOwn(trust, "content") && trust.content !== print) return "changed";
  if (summary.risk === "high" && trust.always !== true) return "command";
  return null;
}

export function trustOf(summary, confirmed, before, print) {
  return {
    risk: summary.risk,
    ...(typeof print === "string" ? { content: print } : {}),
    domains: [...summary.domains],
    plugins: [...summary.plugins],
    ...(summary.services?.length ? { services: [...summary.services] } : {}),
    ai: summary.ai,
    always: confirmed === "always" || (before?.always === true && summary.risk === "high" && (typeof print !== "string" || before.content === undefined || before.content === print)),
  };
}

function paramValue(param, value) {
  if (param.type === "boolean") return typeof value === "boolean" ? value : value === "true" ? true : value === "false" ? false : undefined;
  if (param.type === "number") {
    const number = typeof value === "number" ? value : typeof value === "string" && value.trim() !== "" ? Number(value) : NaN;
    return Number.isFinite(number) ? number : undefined;
  }
  if (typeof value !== "string" && typeof value !== "number") return undefined;
  const text = String(value);
  return param.type === "select" && !param.options.includes(text) ? undefined : text;
}

export function resolveParams(doc, given, remembered = {}) {
  const params = doc.params ?? [];
  const values = {};
  const ask = [];
  const keep = {};
  for (const param of params) {
    const fromCaller = given && Object.hasOwn(given, param.id) ? paramValue(param, given[param.id]) : undefined;
    const fromMemory = param.remember && Object.hasOwn(remembered, param.id) ? paramValue(param, remembered[param.id]) : undefined;
    const value = fromCaller ?? fromMemory ?? param.default ?? (param.type === "boolean" ? false : "");
    values[param.id] = value;
    if (param.remember && fromCaller !== undefined) keep[param.id] = fromCaller;
    if (given === undefined && (!param.remember || fromMemory === undefined)) ask.push({ ...param, value });
  }
  return { values, ask, keep };
}

export function setupHintOf(missing) {
  if (missing.length === 0) return null;
  const [first] = missing;
  const zh = pickText(first.title, "zh-CN");
  const en = pickText(first.title, "en");
  const more = missing.length > 1 ? missing.length - 1 : 0;
  return {
    "zh-CN": `还差一步：给「${zh}」填 ${first.names.join("、")}${more ? `，还有 ${more} 个动作` : ""}`,
    en: `One more step: fill in ${first.names.join(", ")} for "${en}"${more ? ` and ${more} more` : ""}`,
  };
}
