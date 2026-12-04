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

export type AiStatus = {
  engine: TranslationEngine;
  /** A key or address is set, so `ask` can reach the engine; nothing is sent to check it. */
  ready: boolean;
  /** The engine runs on this computer, so questions and pictures stay here. */
  local: boolean;
  /** The user marked the chosen model as one that can see pictures (Settings > Translation). Plugin hosts cannot read that setting and always say false. */
  images: boolean;
};

export type AiMethods = {
  ask(params: { messages: AiMessage[]; system?: string; engine?: EngineChoice }): AiAnswer;
  status(params: { engine?: EngineChoice }): AiStatus;
};

export type AiProgress = {
  ask: { piece: string };
};

/** @since 0.3.15-beta.3 */
export const aiV1: ServiceDefinition<AiMethods, Record<string, never>, AiProgress>;
