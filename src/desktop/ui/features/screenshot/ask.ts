import type { AiMessage } from "@fuyu/plugin-services";
import { lineText, type OcrWord } from "./redact.ts";

export const ASK_CONSENT_KEY = "fuyu-screenshot-ask-consent";
export const MAX_SCREENSHOT_TEXT = 8000;
export const MAX_IMAGE_SIDE = 1600;
export const MAX_QUESTION = 2000;
const MAX_SENT_TURNS = 8;
export const MAX_SENT_CHARACTERS = 19_000;
const MAX_CONSENTS = 32;

export type ScreenshotSource = { kind: "image"; image: string } | { kind: "text"; text: string };

export type SentTurn = { question: string; answer: string };

type ConsentStorage = Pick<Storage, "getItem" | "setItem">;

export function screenshotText(lines: readonly (readonly OcrWord[])[]): string {
  return lines.map((line) => lineText(line).text.trim()).filter(Boolean).join("\n").slice(0, MAX_SCREENSHOT_TEXT);
}

export function fitWithin(width: number, height: number, max = MAX_IMAGE_SIDE): { width: number; height: number } {
  const longest = Math.max(width, height);
  if (longest <= max) return { width, height };
  const ratio = max / longest;
  return { width: Math.max(1, Math.round(width * ratio)), height: Math.max(1, Math.round(height * ratio)) };
}

function hostOf(address: string): string {
  try {
    return new URL(address.trim()).host.toLowerCase();
  } catch {
    return address.trim().toLowerCase();
  }
}

export function consentKeyFor(engine: string, customBaseUrl: string): string {
  return engine === "custom" ? `custom:${hostOf(customBaseUrl)}` : engine;
}

export function customHostOf(customBaseUrl: string): string {
  return hostOf(customBaseUrl);
}

export function loadImageConsent(storage: ConsentStorage): string[] {
  try {
    const saved: unknown = JSON.parse(storage.getItem(ASK_CONSENT_KEY) ?? "[]");
    return Array.isArray(saved) ? saved.filter((entry): entry is string => typeof entry === "string" && entry.length > 0 && entry.length <= 300) : [];
  } catch {
    return [];
  }
}

export function saveImageConsent(storage: ConsentStorage, key: string) {
  const kept = loadImageConsent(storage).filter((entry) => entry !== key);
  storage.setItem(ASK_CONSENT_KEY, JSON.stringify([...kept, key].slice(-MAX_CONSENTS)));
}

export function needsImageConsent(status: { images: boolean; local: boolean }, key: string, consented: readonly string[]): boolean {
  return status.images && !status.local && !consented.includes(key);
}

export function systemPrompt(source: ScreenshotSource): string {
  const what = source.kind === "image"
    ? "The picture in the first message is the part of the screen they selected."
    : "The first message holds, between <screenshot-text> tags, the text read from the part of the screen they selected on their computer; it may have misread characters or lines out of order, and you cannot see the picture.";
  return `The user took a screenshot and is asking about it. ${what} Answer in the language of the user's question, briefly and to the point, using Markdown when it helps.`;
}

function opening(source: ScreenshotSource, question: string): AiMessage {
  if (source.kind === "image") return { role: "user", text: question, images: [source.image] };
  return { role: "user", text: `<screenshot-text>\n${source.text}\n</screenshot-text>\n\n${question}` };
}

export function screenshotMessages(source: ScreenshotSource, done: readonly SentTurn[], question: string): AiMessage[] {
  const [opener, ...rest] = done.filter((turn) => turn.answer.trim());
  let room = MAX_SENT_CHARACTERS - (opening(source, question).text ?? "").length;
  const fits = (turn: SentTurn) => {
    const size = turn.question.length + turn.answer.length;
    if (size > room) return false;
    room -= size;
    return true;
  };
  const kept: SentTurn[] = [];
  const isOpenerKept = opener !== undefined && fits(opener);
  for (const turn of rest.slice(-(MAX_SENT_TURNS - 1)).reverse()) {
    if (!fits(turn)) break;
    kept.unshift(turn);
  }
  const first = isOpenerKept ? opener : kept.shift();
  if (!first) return [opening(source, question)];
  return [
    opening(source, first.question),
    { role: "assistant", text: first.answer },
    ...kept.flatMap((turn) => [{ role: "user" as const, text: turn.question }, { role: "assistant" as const, text: turn.answer }]),
    { role: "user", text: question },
  ];
}

export function questionFor(text: string, fallback: string): string {
  return (text.trim() || fallback).slice(0, MAX_QUESTION);
}

export const PANEL_WIDTH = 360;
const PANEL_GAP = 8;
const PANEL_EDGE = 4;
const PANEL_MIN_HEIGHT = 240;

type Box = { left: number; top: number; right: number; bottom: number };

export function panelPlace(area: { x: number; y: number; width: number; height: number }, view: { width: number; height: number }, avoid?: Box) {
  const width = Math.min(PANEL_WIDTH, view.width - PANEL_EDGE * 2);
  const right = area.x + area.width + PANEL_GAP;
  const leftSide = area.x - PANEL_GAP - width;
  const left = right + width <= view.width - PANEL_EDGE ? right : leftSide >= PANEL_EDGE ? leftSide : Math.max(PANEL_EDGE, view.width - width - PANEL_EDGE);
  let top = Math.min(Math.max(PANEL_EDGE, area.y), Math.max(PANEL_EDGE, view.height - PANEL_MIN_HEIGHT - PANEL_EDGE));
  let bottom = view.height - PANEL_EDGE;
  if (avoid && left < avoid.right && left + width > avoid.left && top < avoid.bottom && bottom > avoid.top) {
    if (avoid.top - PANEL_GAP - top >= PANEL_MIN_HEIGHT) bottom = avoid.top - PANEL_GAP;
    else if (view.height - PANEL_EDGE - (avoid.bottom + PANEL_GAP) >= PANEL_MIN_HEIGHT) top = avoid.bottom + PANEL_GAP;
    else if (avoid.top - PANEL_GAP - PANEL_EDGE >= PANEL_MIN_HEIGHT) {
      top = PANEL_EDGE;
      bottom = avoid.top - PANEL_GAP;
    }
  }
  return { left, top, width, maxHeight: bottom - top };
}
