import { compareVersions } from "../semver.mjs";
import { checkActionText } from "./index.mjs";
import { ACTION_SUFFIX } from "./validate.mjs";

export const REVIEW_TIERS = Object.freeze(["green", "yellow", "red"]);

const PATH = /^actions\/([A-Za-z0-9](?:[A-Za-z0-9-]{0,38}))\/([a-z0-9][a-z0-9._-]*)\.fuyu-action\.json$/;

const REASONS = {
  invalid: { tier: "red", "zh-CN": (n) => `格式校验没过（${n} 处）`, en: (n) => `Does not pass the format check (${n} problem${n === 1 ? "" : "s"})` },
  "not-canonical": { tier: "red", "zh-CN": () => "文件要写成两格缩进的 JSON，结尾一个换行（设置里「导出文件」就是这样）", en: () => "The file must be JSON indented by two spaces with one newline at the end (what Export file writes)" },
  "id-mismatch": { tier: "red", "zh-CN": (id) => `id 要和文件位置对上：${id}`, en: (id) => `The id must match where the file is: ${id}` },
  "not-newer": { tier: "red", "zh-CN": (v) => `版本号要比上一版 ${v} 新`, en: (v) => `The version must be newer than ${v}, the one listed now` },
  "previous-unreadable": { tier: "red", "zh-CN": () => "读不出市场上的上一版，没法比较，要维护者看一下", en: () => "Cannot read the version listed now, so nothing can be compared; a maintainer has to look" },
  run: { tier: "red", "zh-CN": () => "带「运行程序」步骤，市场第一版不收", en: () => "Has a run step, which the market does not take yet" },
  high: { tier: "red", "zh-CN": () => "有高风险步骤，市场第一版不收", en: () => "Has a high-risk step, which the market does not take yet" },
  medium: { tier: "yellow", "zh-CN": () => "有中风险步骤（联网、AI 或调插件命令）", en: () => "Has medium-risk steps (network, AI or plugin commands)" },
  first: { tier: "yellow", "zh-CN": () => "第一次上架", en: () => "First listing" },
  "new-domains": { tier: "yellow", "zh-CN": (list) => `比上一版多连：${list}`, en: (list) => `Connects to more than the last version: ${list}` },
  "new-plugins": { tier: "yellow", "zh-CN": (list) => `比上一版多调插件：${list}`, en: (list) => `Calls more plugins than the last version: ${list}` },
  "new-secrets": { tier: "yellow", "zh-CN": (list) => `比上一版多用了密钥：${list}`, en: (list) => `Uses more secrets than the last version: ${list}` },
  "new-ai": { tier: "yellow", "zh-CN": () => "比上一版多用了 AI", en: () => "Uses AI, which the last version did not" },
};

const reason = (code, arg) => ({ code, tier: REASONS[code].tier, "zh-CN": REASONS[code]["zh-CN"](arg), en: REASONS[code].en(arg) });

export const canonicalActionText = (doc) => `${JSON.stringify(doc, null, 2)}\n`;

export function actionIdOfPath(path) {
  const match = PATH.exec(typeof path === "string" ? path : "");
  return match ? `@${match[1].toLowerCase()}/${match[2]}` : null;
}

export const actionPathOf = (github, id) => `actions/${github}/${id.slice(id.indexOf("/") + 1)}${ACTION_SUFFIX}`;

const added = (now, before) => now.filter((item) => !before.includes(item));

function previousOf(text) {
  if (typeof text !== "string") return null;
  const result = checkActionText(text, { kind: "market" });
  return result.ok ? { version: JSON.parse(text).version, summary: result.summary } : null;
}

function hasStepType(steps, type) {
  if (!Array.isArray(steps)) return false;
  return steps.some((step) => step?.type === type || (step?.type === "branch" && (hasStepType(step.then, type) || hasStepType(step.else, type))));
}

export function reviewActionText(text, { previousText = null, expectedId = null } = {}) {
  const reasons = [];
  const previous = previousOf(previousText);
  if (typeof previousText === "string" && !previous) reasons.push(reason("previous-unreadable"));
  const result = checkActionText(text, { kind: "market" });
  if (!result.ok) {
    reasons.push(reason("invalid", result.errors.length));
    return { tier: "red", reasons, check: result, summary: null, doc: null };
  }
  const doc = JSON.parse(text);
  const summary = result.summary;
  if (text !== canonicalActionText(doc)) reasons.push(reason("not-canonical"));
  if (expectedId !== null && doc.id !== expectedId) reasons.push(reason("id-mismatch", expectedId));
  if (previous && compareVersions(doc.version, previous.version) <= 0) reasons.push(reason("not-newer", previous.version));
  const runs = hasStepType(doc.steps, "run");
  if (runs) reasons.push(reason("run"));
  else if (summary.risk === "high") reasons.push(reason("high"));
  if (summary.risk === "medium") reasons.push(reason("medium"));
  if (!previous && typeof previousText !== "string") reasons.push(reason("first"));
  else if (previous) {
    const domains = added(summary.domains, previous.summary.domains);
    const plugins = added(summary.plugins, previous.summary.plugins);
    if (domains.length > 0) reasons.push(reason("new-domains", domains.join(", ")));
    if (plugins.length > 0) reasons.push(reason("new-plugins", plugins.join(", ")));
    const secrets = added(summary.secrets, previous.summary.secrets);
    if (secrets.length > 0) reasons.push(reason("new-secrets", secrets.join(", ")));
    if (summary.ai && !previous.summary.ai) reasons.push(reason("new-ai"));
  }
  const tier = reasons.some((item) => item.tier === "red") ? "red" : reasons.length > 0 ? "yellow" : "green";
  return { tier, reasons, check: result, summary, doc };
}
