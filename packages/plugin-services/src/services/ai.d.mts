import type { ServiceDefinition } from "../define.mjs";
import type { EngineChoice, TranslationEngine } from "./translator.mjs";

export type AiMessage = {
  role: "user" | "assistant";
  text?: string;
  images?: string[];
};

export type AiAnswer = {
  text: string;
  engine: TranslationEngine;
  local: boolean;
};

export type AiMethods = {
  ask(params: { messages: AiMessage[]; system?: string; engine?: EngineChoice }): AiAnswer;
};

export type AiProgress = {
  ask: { piece: string };
};

export const aiV1: ServiceDefinition<AiMethods, Record<string, never>, AiProgress>;
