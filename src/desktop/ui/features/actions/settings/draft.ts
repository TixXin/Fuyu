import { STEP_TYPES, type ActionProblem, type StepType } from "./validator.ts";

export type DraftStep = { type: StepType; id?: string; [field: string]: unknown };
export type DraftDoc = { format: 1 | 2; id: string; title: unknown; steps: DraftStep[]; [field: string]: unknown };
export type DraftLocale = "zh-CN" | "en";

export const OUTPUT_STEPS: ReadonlySet<StepType> = new Set<StepType>(["transform", "todo", "http", "ai", "command", "run", "branch", "service", "intent"]);
const FORM_STEPS: ReadonlySet<StepType> = new Set<StepType>(["transform", "show", "copy", "paste", "openUrl", "todo", "note", "http", "ai", "command", "run"]);
export const STEP_CHOICES: readonly StepType[] = STEP_TYPES.filter((type) => FORM_STEPS.has(type));

const KEPT_WHEN_EMPTY: ReadonlySet<string> = new Set(["replacement", "prompt"]);
const ID_LETTERS = "abcdefghijklmnopqrstuvwxyz0123456789";
const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export function newLocalId(random: () => number = Math.random): string {
  let tail = "";
  for (let index = 0; index < 8; index += 1) tail += ID_LETTERS[Math.floor(random() * ID_LETTERS.length) % ID_LETTERS.length];
  return `local/${tail}`;
}

export function isLocalId(id: unknown): boolean {
  return typeof id === "string" && id.startsWith("local/");
}

export function textOf(value: unknown, locale: DraftLocale): string {
  if (typeof value === "string") return value;
  if (!isObject(value)) return "";
  const own = value[locale];
  if (typeof own === "string") return own;
  const other = value[locale === "en" ? "zh-CN" : "en"];
  return typeof other === "string" ? other : "";
}

export function inputOf(doc: DraftDoc): "none" | "text" {
  return isObject(doc.accepts) && doc.accepts.input === "text" ? "text" : "none";
}

export function toDraft(doc: Record<string, unknown>): DraftDoc {
  const copy = structuredClone(doc);
  const steps = Array.isArray(copy.steps) ? copy.steps.filter(isObject).map((step) => step as DraftStep) : [];
  const format = copy.format === 2 ? 2 : 1;
  return { ...copy, format, id: typeof copy.id === "string" ? copy.id : newLocalId(), title: copy.title ?? "", steps };
}

export function copyAsLocal(doc: DraftDoc, locale: DraftLocale, suffix: string, id: string = newLocalId()): DraftDoc {
  const copy = toDraft(doc);
  delete copy.version;
  delete copy.engines;
  return { ...copy, id, title: `${textOf(doc.title, locale)}${suffix}` };
}

export function lastOutputBefore(steps: readonly DraftStep[], index: number): number {
  for (let at = Math.min(index, steps.length) - 1; at >= 0; at -= 1) {
    if (OUTPUT_STEPS.has(steps[at].type)) return at;
  }
  return -1;
}

function sourceText(doc: DraftDoc, index: number): string {
  if (lastOutputBefore(doc.steps, index) >= 0) return "{{prev}}";
  return inputOf(doc) === "text" ? "{{input}}" : "";
}

export function defaultStep(type: StepType, doc: DraftDoc, index: number = doc.steps.length): DraftStep {
  const text = sourceText(doc, index);
  const query = inputOf(doc) === "text" ? "{{input|url}}" : "";
  switch (type) {
    case "transform": return { type, op: "trim", text };
    case "show": return { type, text, actions: ["copy"] };
    case "copy": return { type, text };
    case "paste": return { type, text };
    case "openUrl": return { type, url: `https://www.google.com/search?q=${query}` };
    case "todo": return { type, title: text };
    case "note": return { type, append: text };
    case "http": return { type, method: "GET", url: `https://example.com/?q=${query}` };
    case "ai": return { type, task: "summarize", text };
    case "command": return { type, plugin: "todos", command: "" };
    case "run": return { type, program: "", args: [] };
    case "branch": return { type, when: { notEmpty: true }, then: [{ type: "show", text }] };
    case "service": return { type, service: "todos/v1", method: "list" };
    case "intent": return { type, payloadType: "text/plain", text };
  }
}

export function moveStep<T>(steps: readonly T[], from: number, to: number): T[] {
  const next = [...steps];
  if (from < 0 || from >= next.length) return next;
  const target = Math.max(0, Math.min(next.length - 1, to));
  const [moved] = next.splice(from, 1);
  next.splice(target, 0, moved);
  return next;
}

export type GroupedProblems = { steps: Map<number, ActionProblem[]>; other: ActionProblem[] };

export function groupProblems(problems: readonly ActionProblem[]): GroupedProblems {
  const steps = new Map<number, ActionProblem[]>();
  const other: ActionProblem[] = [];
  for (const problem of problems) {
    const match = /^steps\[(\d+)\](?:\.(.*))?$/.exec(problem.path);
    if (!match) {
      other.push(problem);
      continue;
    }
    const index = Number(match[1]);
    const list = steps.get(index) ?? [];
    list.push({ path: match[2] ?? "", message: problem.message });
    steps.set(index, list);
  }
  return { steps, other };
}

export type VariableChoice =
  | { kind: "input" | "prev" | "today" | "now" }
  | { kind: "param"; name: string }
  | { kind: "step"; index: number; name: string | null };

export function variablesAt(doc: DraftDoc, index: number): VariableChoice[] {
  const choices: VariableChoice[] = [];
  if (inputOf(doc) === "text") choices.push({ kind: "input" });
  if (lastOutputBefore(doc.steps, index) >= 0) choices.push({ kind: "prev" });
  doc.steps.slice(0, index).forEach((step, at) => {
    if (OUTPUT_STEPS.has(step.type)) choices.push({ kind: "step", index: at, name: typeof step.id === "string" && step.id ? step.id : null });
  });
  if (Array.isArray(doc.params)) {
    for (const param of doc.params) if (isObject(param) && typeof param.id === "string") choices.push({ kind: "param", name: param.id });
  }
  choices.push({ kind: "today" }, { kind: "now" });
  return choices;
}

function freeStepId(steps: readonly DraftStep[], index: number): string {
  const taken = new Set(steps.map((step) => step.id).filter((id): id is string => typeof id === "string"));
  let name = `step${index + 1}`;
  for (let extra = 2; taken.has(name); extra += 1) name = `step${index + 1}_${extra}`;
  return name;
}

export function withStepId(doc: DraftDoc, index: number): { doc: DraftDoc; name: string } {
  const step = doc.steps[index];
  if (typeof step?.id === "string" && step.id) return { doc, name: step.id };
  const name = freeStepId(doc.steps, index);
  return { doc: { ...doc, steps: doc.steps.map((item, at) => (at === index ? { ...item, id: name } : item)) }, name };
}

export function variableToken(choice: VariableChoice, name: string | null, encode: boolean): string {
  const filter = encode ? "|url" : "";
  switch (choice.kind) {
    case "param": return `{{params.${choice.name}${filter}}}`;
    case "step": return `{{steps.${name ?? choice.name ?? ""}${filter}}}`;
    default: return `{{${choice.kind}${filter}}}`;
  }
}

export function insertAt(text: string, token: string, start: number | null, end: number | null): { text: string; caret: number } {
  const from = start === null ? text.length : Math.max(0, Math.min(text.length, start));
  const to = end === null ? from : Math.max(from, Math.min(text.length, end));
  return { text: `${text.slice(0, from)}${token}${text.slice(to)}`, caret: from + token.length };
}

export function setStepField(doc: DraftDoc, index: number, field: string, value: unknown): DraftDoc {
  return {
    ...doc,
    steps: doc.steps.map((step, at) => {
      if (at !== index) return step;
      const next = { ...step };
      if (value === undefined || (value === "" && !KEPT_WHEN_EMPTY.has(field))) delete next[field];
      else next[field] = value;
      if (field === "op" && value === "replace" && next.replacement === undefined) next.replacement = "";
      return next;
    }),
  };
}

export function setDocField(doc: DraftDoc, field: string, value: unknown): DraftDoc {
  const next = { ...doc };
  if (value === undefined || value === "") delete next[field];
  else next[field] = value;
  return next;
}

export function setInput(doc: DraftDoc, input: "none" | "text"): DraftDoc {
  if (input === "none") {
    const next = { ...doc };
    delete next.accepts;
    return next;
  }
  const accepts = isObject(doc.accepts) ? doc.accepts : {};
  return { ...doc, accepts: { ...accepts, input: "text" } };
}

export function parseJsonDraft(text: string): { value: Record<string, unknown> | null; error: string | null } {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch (error) {
    return { value: null, error: error instanceof Error ? error.message : String(error) };
  }
  if (!isObject(value)) return { value: null, error: "not-object" };
  return { value, error: null };
}
