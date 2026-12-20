import type { Gate } from "./approvalGate.ts";
import { visible } from "./visibleText.ts";

export type QuestionOption = {
  label: string;
  description?: string;
};

export type ApprovalQuestion = {
  question: string;
  header?: string;
  multiSelect: boolean;
  allowCustom: boolean;
  options: QuestionOption[];
};

export type DisplayQuestionOption = {
  rawLabel: string;
  label: string;
  description: string | null;
};

export type DisplayQuestion = {
  rawQuestion: string;
  question: string;
  header: string | null;
  multiSelect: boolean;
  allowCustom: boolean;
  options: DisplayQuestionOption[];
};

export type QuestionViewModel = {
  questions: DisplayQuestion[];
  fullText: string;
  invisible: boolean;
  truncated: boolean;
};

export type QuestionPick = {
  labels: string[];
  text: string;
};

export type QuestionAnswers = Record<string, string>;

export const EMPTY_QUESTION_PICK: QuestionPick = { labels: [], text: "" };

const MAX_QUESTIONS = 32;
const MAX_OPTIONS = 32;
const MAX_QUESTION_CHARS = 4000;
const MAX_HEADER_CHARS = 200;
const MAX_LABEL_CHARS = 500;
const MAX_DESC_CHARS = 2000;
const MAX_ANSWER_CHARS = 2000;
const TRUNCATED_KEYS = ["truncated", "_truncated", "__truncated", "isTruncated", "inputTruncated", "toolInputTruncated"];
const TRUNCATED_TAIL = /(\[\s*(\.\.\.|…)?\s*truncated[^\]\n]*\]|<truncated[^>\n]*>|\(\s*(\.\.\.|…)?\s*truncated[^)\n]*\)|(\.\.\.|…)\s*truncated)\s*$/i;

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function trimmedText(value: unknown, max: number): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  return trimmed.length > 0 && [...trimmed].length <= max ? trimmed : null;
}

function readOption(raw: unknown): QuestionOption | null {
  if (!isRecord(raw)) return null;
  const label = trimmedText(raw.label, MAX_LABEL_CHARS);
  if (!label) return null;
  const description = trimmedText(raw.description, MAX_DESC_CHARS);
  return description ? { label, description } : { label };
}

export function readQuestions(raw: unknown): ApprovalQuestion[] | null {
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > MAX_QUESTIONS) return null;
  const seen = new Set<string>();
  const out: ApprovalQuestion[] = [];
  for (const entry of raw) {
    if (!isRecord(entry)) return null;
    const question = trimmedText(entry.question, MAX_QUESTION_CHARS);
    if (!question || seen.has(question)) return null;
    if (typeof entry.multiSelect !== "boolean" || typeof entry.allowCustom !== "boolean") return null;
    if (!Array.isArray(entry.options) || entry.options.length > MAX_OPTIONS) return null;
    const options: QuestionOption[] = [];
    for (const option of entry.options) {
      const parsed = readOption(option);
      if (!parsed) return null;
      options.push(parsed);
    }
    if (!entry.allowCustom && options.length === 0) return null;
    const header = trimmedText(entry.header, MAX_HEADER_CHARS);
    seen.add(question);
    out.push({
      question,
      ...(header ? { header } : {}),
      multiSelect: entry.multiSelect,
      allowCustom: entry.allowCustom,
      options,
    });
  }
  return out;
}

function hasTruncationFlag(source: unknown): boolean {
  if (!isRecord(source)) return false;
  return TRUNCATED_KEYS.some((key) => source[key] === true || source[key] === "true");
}

export function buildQuestionViewModel(
  questions: readonly ApprovalQuestion[],
  meta?: { toolInput?: unknown; item?: unknown },
): QuestionViewModel {
  let invisible = false;
  let truncated = hasTruncationFlag(meta?.item) || hasTruncationFlag(meta?.toolInput);
  const show = (raw: string): string => {
    if (TRUNCATED_TAIL.test(raw)) truncated = true;
    const out = visible(raw);
    if (out.changed) invisible = true;
    return out.text;
  };
  const lines: string[] = [];
  const display: DisplayQuestion[] = questions.map((entry) => {
    const header = entry.header ? show(entry.header) : null;
    const question = show(entry.question);
    if (header) lines.push(header);
    lines.push(question);
    const options: DisplayQuestionOption[] = entry.options.map((opt) => {
      const label = show(opt.label);
      const description = opt.description ? show(opt.description) : null;
      lines.push(description ? `${label} — ${description}` : label);
      return { rawLabel: opt.label, label, description };
    });
    return {
      rawQuestion: entry.question,
      question,
      header,
      multiSelect: entry.multiSelect,
      allowCustom: entry.allowCustom,
      options,
    };
  });
  return {
    questions: display,
    fullText: lines.join("\n"),
    invisible,
    truncated,
  };
}

export function questionGate(
  model: Pick<QuestionViewModel, "invisible" | "truncated">,
  view: { expanded: boolean; fit: boolean },
): Gate {
  if (model.truncated) return "computer";
  if (view.expanded) return "approve";
  return model.invisible || !view.fit ? "expand" : "approve";
}

export function toggleQuestionOption(pick: QuestionPick, question: ApprovalQuestion, rawLabel: string): QuestionPick {
  if (!question.options.some((opt) => opt.label === rawLabel)) return pick;
  if (!question.multiSelect) return { labels: [rawLabel], text: "" };
  const next = pick.labels.includes(rawLabel) ? pick.labels.filter((item) => item !== rawLabel) : [...pick.labels, rawLabel];
  const ordered = question.options.map((opt) => opt.label).filter((label) => next.includes(label));
  return { labels: ordered, text: "" };
}

export function setQuestionCustomText(question: ApprovalQuestion, text: string): QuestionPick {
  if (!question.allowCustom) return EMPTY_QUESTION_PICK;
  return { labels: [], text };
}

export function answerForQuestion(question: ApprovalQuestion, pick: QuestionPick | undefined): string | null {
  if (!pick) return null;
  if (question.allowCustom) {
    const custom = pick.text.trim();
    if (custom) {
      return [...custom].length <= MAX_ANSWER_CHARS ? custom : null;
    }
  }
  if (pick.labels.length === 0) return null;
  const valid = question.options.map((opt) => opt.label).filter((label) => pick.labels.includes(label));
  if (valid.length === 0) return null;
  if (!question.multiSelect) return valid[0];
  const joined = valid.join(", ");
  return [...joined].length <= MAX_ANSWER_CHARS ? joined : null;
}

export function answeredQuestionCount(
  questions: readonly ApprovalQuestion[],
  picks: readonly (QuestionPick | undefined)[],
): number {
  let count = 0;
  for (let index = 0; index < questions.length; index += 1) {
    if (answerForQuestion(questions[index], picks[index]) !== null) count += 1;
  }
  return count;
}

export function buildQuestionAnswers(
  questions: readonly ApprovalQuestion[],
  picks: readonly (QuestionPick | undefined)[],
): QuestionAnswers | null {
  if (questions.length === 0) return null;
  const answers: QuestionAnswers = {};
  for (let index = 0; index < questions.length; index += 1) {
    const answer = answerForQuestion(questions[index], picks[index]);
    if (answer === null) return null;
    answers[questions[index].question] = answer;
  }
  return answers;
}

export function validateSubmittedAnswers(
  questions: readonly ApprovalQuestion[],
  raw: unknown,
): QuestionAnswers | null {
  if (!isRecord(raw) || questions.length === 0) return null;
  const entries = Object.entries(raw);
  if (entries.length !== questions.length) return null;
  const out: QuestionAnswers = {};
  for (const question of questions) {
    const value = raw[question.question];
    if (typeof value !== "string" || !value.trim() || [...value].length > MAX_ANSWER_CHARS) return null;
    const optionLabels = question.options.map((opt) => opt.label);
    if (optionLabels.includes(value)) {
      out[question.question] = value;
      continue;
    }
    if (question.multiSelect) {
      const parts = value.split(", ");
      const unique = new Set(parts);
      if (parts.length > 0 && unique.size === parts.length && parts.every((part) => optionLabels.includes(part))) {
        out[question.question] = optionLabels.filter((label) => unique.has(label)).join(", ");
        continue;
      }
    }
    if (!question.allowCustom) return null;
    out[question.question] = value.trim();
  }
  return out;
}
