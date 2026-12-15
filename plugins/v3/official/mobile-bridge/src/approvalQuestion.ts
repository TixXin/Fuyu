import type { ApprovalQuestion, ApprovalQuestionOption } from "@fuyu/plugin-services";
import { ParamError } from "./model.ts";

const MAX_QUESTIONS = 32;
const MAX_OPTIONS = 32;
const MAX_QUESTION_CHARS = 4000;
const MAX_HEADER_CHARS = 200;
const MAX_LABEL_CHARS = 500;
const MAX_DESC_CHARS = 2000;
const MAX_ANSWER_CHARS = 2000;

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function trimmedText(value: unknown, max: number): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  return trimmed.length > 0 && [...trimmed].length <= max ? trimmed : null;
}

function validOption(raw: unknown): ApprovalQuestionOption | null {
  if (!isRecord(raw)) return null;
  const label = trimmedText(raw.label, MAX_LABEL_CHARS);
  if (!label) return null;
  const description = trimmedText(raw.description, MAX_DESC_CHARS);
  return description ? { label, description } : { label };
}

export function validQuestions(raw: unknown): ApprovalQuestion[] | null {
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > MAX_QUESTIONS) return null;
  const seen = new Set<string>();
  const out: ApprovalQuestion[] = [];
  for (const entry of raw) {
    if (!isRecord(entry)) return null;
    const question = trimmedText(entry.question, MAX_QUESTION_CHARS);
    if (!question || seen.has(question)) return null;
    if (typeof entry.multiSelect !== "boolean" || typeof entry.allowCustom !== "boolean") return null;
    if (!Array.isArray(entry.options) || entry.options.length > MAX_OPTIONS) return null;
    const options: ApprovalQuestionOption[] = [];
    for (const option of entry.options) {
      const parsed = validOption(option);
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

export function parsePhoneAnswers(raw: unknown): Record<string, string> {
  if (!isRecord(raw)) throw new ParamError("answers must be an object");
  const entries = Object.entries(raw);
  if (entries.length === 0 || entries.length > MAX_QUESTIONS) {
    throw new ParamError(`answers must contain 1 to ${MAX_QUESTIONS} entries`);
  }
  const out: Record<string, string> = {};
  for (const [key, value] of entries) {
    if (!key.trim() || [...key].length > MAX_QUESTION_CHARS) {
      throw new ParamError("answers keys must be non-empty question strings");
    }
    if (typeof value !== "string" || !value.trim() || [...value].length > MAX_ANSWER_CHARS) {
      throw new ParamError(`answer values must be non-empty strings of at most ${MAX_ANSWER_CHARS} characters`);
    }
    out[key] = value;
  }
  return out;
}
