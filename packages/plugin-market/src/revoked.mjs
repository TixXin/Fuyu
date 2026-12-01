import { checkHeader, parseName } from "./index-format.mjs";
import { checkUnique, isLocalized, isObject, isText, problems } from "./fields.mjs";
import { isValidVersion } from "./semver.mjs";

export const LEVELS = ["warn", "disable"];

const ID = /^[a-z0-9][a-z0-9._-]{0,127}$/;

function checkEntries(report, list, key) {
  list.forEach((entry, i) => {
    const path = `${key}[${i}]`;
    if (!report.check(isObject(entry), path, "must be an object")) return;
    report.check(ID.test(entry.id ?? ""), `${path}.id`, "must be a lowercase id");
    report.check(parseName(entry.name) !== null, `${path}.name`, "must be @<scope>/<name>");
    report.check(entry.version === "*" || isValidVersion(entry.version), `${path}.version`, 'must be a version or "*"');
    report.check(LEVELS.includes(entry.level), `${path}.level`, `must be ${LEVELS.join(" or ")}`);
    report.check(isLocalized(entry.reason), `${path}.reason`, "needs zh-CN and en");
  });
}

export function validateRevoked(doc) {
  const report = problems();
  if (!checkHeader(report, doc)) return report.list;
  const entries = Array.isArray(doc.entries) ? doc.entries : [];
  if (report.check(Array.isArray(doc.entries), "entries", "must be a list")) checkEntries(report, doc.entries, "entries");
  const actions = doc.actions === undefined ? [] : doc.actions;
  if (report.check(Array.isArray(actions), "actions", "must be a list")) checkEntries(report, actions, "actions");
  const all = [...entries, ...(Array.isArray(actions) ? actions : [])];
  const seen = new Set();
  all.forEach((entry, i) => {
    const id = entry?.id;
    if (id === undefined) return;
    const path = i < entries.length ? `entries[${i}]` : `actions[${i - entries.length}]`;
    if (seen.has(id)) report.add(path, `duplicate id ${JSON.stringify(id)}`);
    seen.add(id);
  });
  if (report.check(Array.isArray(doc.withdrawn), "withdrawn", "must be a list")) {
    const ids = new Set(all.map((entry) => entry?.id));
    doc.withdrawn.forEach((item, i) => {
      const path = `withdrawn[${i}]`;
      if (!report.check(isObject(item), path, "must be an object")) return;
      report.check(isText(item.id) && ids.has(item.id), `${path}.id`, "must name an entry in this list");
      report.check(isLocalized(item.reason), `${path}.reason`, "needs zh-CN and en");
    });
    checkUnique(report, doc.withdrawn, (item) => item?.id, "withdrawn", "id");
  }
  return report.list;
}

export const emptyRevocations = () => ({ serial: -1, entries: [], withdrawn: [] });

function mergeList(saved, incoming, known, added) {
  const out = [...(saved ?? [])];
  for (const entry of incoming ?? []) {
    if (known.has(entry.id)) continue;
    const { id, name, version, level, reason } = entry;
    out.push({ id, name, version, level, reason });
    known.add(id);
    added.push(id);
  }
  return out;
}

export function mergeRevoked(saved, incoming) {
  const state = saved ?? emptyRevocations();
  if (incoming.serial < state.serial) return { ok: false, reason: "older-serial", state };
  const known = new Set([...state.entries, ...(state.actions ?? [])].map((entry) => entry.id));
  const added = [];
  const entries = mergeList(state.entries, incoming.entries, known, added);
  const actions = mergeList(state.actions, incoming.actions, known, added);
  const withdrawn = [...state.withdrawn];
  const gone = new Set(withdrawn.map((item) => item.id));
  const newlyWithdrawn = [];
  for (const item of incoming.withdrawn) {
    if (gone.has(item.id)) continue;
    withdrawn.push({ id: item.id, reason: item.reason });
    gone.add(item.id);
    newlyWithdrawn.push(item.id);
  }
  return {
    ok: true,
    state: { serial: Math.max(state.serial, incoming.serial), entries, withdrawn, ...(actions.length > 0 ? { actions } : {}) },
    added,
    withdrawn: newlyWithdrawn,
  };
}

export function activeRevocations(state, list = "entries") {
  const gone = new Set((state?.withdrawn ?? []).map((item) => item.id));
  return (state?.[list] ?? []).filter((entry) => !gone.has(entry.id));
}

function levelOf(matches) {
  if (matches.length === 0) return null;
  const level = matches.some((entry) => entry.level === "disable") ? "disable" : "warn";
  return { level, entries: matches };
}

export function revocationOf(state, name, version) {
  return levelOf(activeRevocations(state).filter((entry) => entry.name === name && (entry.version === "*" || entry.version === version)));
}

export function actionRevocationOf(state, id, version) {
  return levelOf(activeRevocations(state, "actions").filter((entry) => entry.name === id && (entry.version === "*" || entry.version === version)));
}
