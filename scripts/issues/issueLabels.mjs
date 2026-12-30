import { EXTERNAL_LABELS, MODE, MODE_PREFIX, PROGRESS, PROGRESS_PREFIX, TRIGGERS, UNTRACKED_LABELS, platformOf } from "./labelCatalog.mjs";

const RANK = [PROGRESS.stuck, PROGRESS.doing, PROGRESS.you, PROGRESS.todo, PROGRESS.review, PROGRESS.merged];
const OVERRIDABLE = new Set([null, PROGRESS.todo]);

export function childrenIndex(tasks) {
  const index = new Map();
  for (const task of tasks) {
    const parent = task.fields.parent;
    if (!parent) continue;
    if (!index.has(parent)) index.set(parent, []);
    index.get(parent).push(task);
  }
  return index;
}

export function workUnits(task, children) {
  const kids = children.get(task.fields.id) ?? [];
  if (!kids.length) return [task];
  return kids.flatMap((kid) => workUnits(kid, children));
}

export function taskProgress(task, landed) {
  const { id, status, needs } = task.fields;
  if (status === "进行中") return PROGRESS.doing;
  if (status === "待用户确认") return PROGRESS.you;
  if (status === "待做") return needs === "user" ? PROGRESS.you : PROGRESS.todo;
  if (status === "已完成") return landed(id) ? PROGRESS.merged : PROGRESS.review;
  return null;
}

export function taskMode(task) {
  if (task.fields.status !== "进行中") return { mode: null };
  if (task.fields.needs === "user") return { mode: MODE.human };
  const platform = platformOf(task.fields.host);
  if (platform) return { mode: MODE[platform] };
  return { mode: null, unknownHost: task.fields.host || "（没写 host）" };
}

function pick(progresses) {
  for (const label of RANK) if (progresses.includes(label)) return label;
  return null;
}

function fromTasks(linked, children, landed) {
  const units = linked.flatMap((task) => workUnits(task, children));
  const progress = pick(units.map((task) => taskProgress(task, landed)));
  const modes = new Set();
  const warnings = [];
  for (const unit of units) {
    const { mode, unknownHost } = taskMode(unit);
    if (mode) modes.add(mode);
    if (unknownHost) warnings.push(`${unit.fields.id} 的机器名 ${unknownHost} 不在 labelCatalog.mjs 的 MACHINES 里，没挂模式标签`);
  }
  return { progress, modes, warnings };
}

function fromTriggers(names) {
  if (names.has(TRIGGERS.stuck)) return { progress: PROGRESS.stuck, mode: null };
  if (names.has(TRIGGERS.cloud)) return { progress: PROGRESS.doing, mode: MODE.cloud };
  if (TRIGGERS.script.some((name) => names.has(name))) return { progress: PROGRESS.doing, mode: MODE.script };
  return null;
}

export function labelNames(issue) {
  return new Set((issue.labels ?? []).map((label) => (typeof label === "string" ? label : label.name)));
}

export function desiredLabels(issue, { tasks = [], children = new Map(), landed = () => false } = {}) {
  const names = labelNames(issue);
  if (String(issue.state ?? "OPEN").toUpperCase() !== "OPEN") return { progress: null, modes: [], warnings: [] };
  if ([...names].some((name) => UNTRACKED_LABELS.has(name))) return { progress: null, modes: [], warnings: [] };
  const base = tasks.length ? fromTasks(tasks, children, landed) : { progress: null, modes: new Set(), warnings: [] };
  let { progress } = base;
  const modes = base.modes;
  const trigger = fromTriggers(names);
  if (trigger && OVERRIDABLE.has(progress)) {
    progress = trigger.progress;
    if (trigger.mode) modes.add(trigger.mode);
  }
  if (!progress && !tasks.length) {
    progress = [...names].find((name) => name.startsWith(PROGRESS_PREFIX)) ?? PROGRESS.triage;
  }
  if (!progress) progress = PROGRESS.triage;
  if ((progress === PROGRESS.doing || progress === PROGRESS.todo) && (issue.closedByPullRequestsReferences ?? []).length) {
    progress = PROGRESS.review;
  }
  return { progress, modes: [...modes].sort(), warnings: base.warnings };
}

export function keepClaim(issue, desired) {
  const names = labelNames(issue);
  if (names.has(PROGRESS.review) && (desired.progress === PROGRESS.todo || desired.progress === PROGRESS.triage || desired.progress === PROGRESS.doing)) {
    return { ...desired, progress: PROGRESS.review, modes: [] };
  }
  if (!names.has(PROGRESS.doing) || (desired.progress !== PROGRESS.todo && desired.progress !== PROGRESS.triage)) return desired;
  const modes = [...names].filter((name) => name.startsWith(MODE_PREFIX) && !EXTERNAL_LABELS.has(name)).sort();
  return { ...desired, progress: PROGRESS.doing, modes };
}

export function isOwned(name) {
  return (name.startsWith(PROGRESS_PREFIX) || name.startsWith(MODE_PREFIX)) && !EXTERNAL_LABELS.has(name);
}

export function labelChanges(issue, desired) {
  const current = labelNames(issue);
  const want = new Set([desired.progress, ...desired.modes].filter(Boolean));
  const add = [...want].filter((name) => !current.has(name));
  const remove = [...current].filter((name) => isOwned(name) && !want.has(name));
  return { add, remove };
}
