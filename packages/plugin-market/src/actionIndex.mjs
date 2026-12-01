import { ACTION_SUFFIX, MAX_ACTION_BYTES, MAX_ACTION_KEYWORDS, RISK_LEVELS } from "./actions/index.mjs";
import { checkUnique, isHex, isHttpsUrl, isLocalized, isObject, isText, isTextArray, isTime, PLATFORMS, parseName } from "./fields.mjs";
import { isValidRange, isValidVersion } from "./semver.mjs";

const ICON = /^(?:[a-z0-9]+(?:-[a-z0-9]+)*|emoji:.{1,32}|text:.{1,12})$/u;

function checkActionVersion(report, entry, path) {
  if (!report.check(isObject(entry), path, "must be an object")) return;
  report.check(isValidVersion(entry.version), `${path}.version`, "must be a semver version");
  report.check(isHttpsUrl(entry.url) && new URL(entry.url).pathname.endsWith(ACTION_SUFFIX), `${path}.url`, `must be an https URL of a ${ACTION_SUFFIX} file`);
  report.check(isHex(entry.sha256, 64), `${path}.sha256`, "must be 64 lowercase hex digits");
  report.check(Number.isSafeInteger(entry.size) && entry.size > 0 && entry.size <= MAX_ACTION_BYTES, `${path}.size`, `must be a byte count up to ${MAX_ACTION_BYTES}`);
  report.check(isObject(entry.engines) && isValidRange(entry.engines.fuyu) && entry.engines.fuyu.trim() !== "", `${path}.engines.fuyu`, "must be a version range");
  report.check(RISK_LEVELS.includes(entry.risk), `${path}.risk`, `must be ${RISK_LEVELS.join(", ")}`);
  report.check(isLocalized(entry.title), `${path}.title`, "needs zh-CN and en");
  report.check(isLocalized(entry.description), `${path}.description`, "needs zh-CN and en");
  if (entry.icon !== undefined) report.check(typeof entry.icon === "string" && ICON.test(entry.icon), `${path}.icon`, "must be a lucide icon name, emoji:… or text:…");
  if (entry.keywords !== undefined) {
    report.check(isTextArray(entry.keywords) && entry.keywords.length <= MAX_ACTION_KEYWORDS, `${path}.keywords`, `must be a list of at most ${MAX_ACTION_KEYWORDS} strings`);
  }
  if (entry.platforms !== undefined) {
    const list = entry.platforms;
    const ok = Array.isArray(list) && list.length > 0 && list.every((p) => PLATFORMS.includes(p)) && new Set(list).size === list.length;
    report.check(ok, `${path}.platforms`, `must list some of ${PLATFORMS.join(", ")}`);
  }
  report.check(isTime(entry.publishedAt), `${path}.publishedAt`, "must be an ISO 8601 time with a zone");
  report.check(isTime(entry.reviewedAt), `${path}.reviewedAt`, "must be an ISO 8601 time with a zone");
  if (entry.urgent !== undefined) {
    report.check(isObject(entry.urgent) && isLocalized(entry.urgent.reason), `${path}.urgent.reason`, "needs zh-CN and en");
  }
}

function checkActionEntry(report, action, path, { settings, checkPublisher }) {
  if (!report.check(isObject(action), path, "must be an object")) return;
  const parsed = parseName(action.id);
  report.check(parsed !== null, `${path}.id`, "must be @<scope>/<name> in lowercase");
  checkPublisher(report, action.publisher, `${path}.publisher`, parsed?.scope, settings);
  if (parsed && isText(action.publisher?.github) && action.publisher?.official === false) {
    report.check(action.publisher.github.toLowerCase() === parsed.scope, `${path}.publisher.github`, `must be the GitHub account of @${parsed.scope}`);
  }
  if (action.firstPublishedAt !== undefined) report.check(isTime(action.firstPublishedAt), `${path}.firstPublishedAt`, "must be an ISO 8601 time with a zone");
  if (!report.check(Array.isArray(action.versions) && action.versions.length > 0, `${path}.versions`, "must list at least one version")) return;
  action.versions.forEach((entry, i) => checkActionVersion(report, entry, `${path}.versions[${i}]`));
  checkUnique(report, action.versions, (entry) => entry?.version, `${path}.versions`, "version");
}

export function checkActions(report, doc, settings, checkPublisher) {
  if (doc.actions === undefined) return;
  if (!report.check(Array.isArray(doc.actions), "actions", "must be a list")) return;
  doc.actions.forEach((action, i) => checkActionEntry(report, action, `actions[${i}]`, { settings, checkPublisher }));
  checkUnique(report, doc.actions, (action) => action?.id, "actions", "id");
}
