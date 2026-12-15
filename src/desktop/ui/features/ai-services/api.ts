import { Channel, invoke } from "@tauri-apps/api/core";
import type { TranslationProvider } from "../../lib/ai-services/providers";
import type { Direction, ReasoningEffort } from "../../lib/ai-services/storage";

export type TranslationService = {
  provider: TranslationProvider;
  baseUrl: string | null;
  model: string | null;
  reasoningEffort?: Exclude<ReasoningEffort, "default"> | null;
};

export function hasTranslationSecret(provider: TranslationProvider) {
  return invoke<boolean>("has_translation_secret", { provider });
}

export function translateText(text: string, direction: Direction | (string & {}), service: TranslationService) {
  return invoke<string>("translate_text", { text, direction, ...service });
}

export function saveTranslationSecret(secret: string, provider: TranslationProvider) {
  return invoke("save_translation_secret", { secret, provider });
}

export function saveTranslationCustomAddress(address: string) {
  return invoke("save_translation_custom_address", { address });
}

export function deleteTranslationSecret(provider: TranslationProvider) {
  return invoke("delete_translation_secret", { provider });
}

export type RewriteTask = "summarize" | "polish" | "grammar" | "translate" | "custom";

export function rewriteText(text: string, task: RewriteTask, service: TranslationService, options: { prompt?: string; onChunk?: (piece: string) => void } = {}) {
  const onChunk = new Channel<string>(options.onChunk);
  return invoke<string>("rewrite_text", { text, task, prompt: options.prompt ?? null, ...service, onChunk });
}

export type AskMessage = {
  role: "user" | "assistant";
  text: string;
  images?: string[];
};

export type Answer = {
  text: string;
  engine: string;
  local: boolean;
};

export function askAi(messages: AskMessage[], service: TranslationService, options: { system?: string; onChunk?: (piece: string) => void } = {}) {
  const onChunk = new Channel<string>(options.onChunk);
  const turns = messages.map((message) => ({ role: message.role, text: message.text, images: message.images ?? [] }));
  return invoke<Answer>("ask_ai", { messages: turns, system: options.system ?? null, ...service, onChunk });
}

export type AiReadiness = {
  engine: string;
  ready: boolean;
  local: boolean;
};

export function getAiStatus(service: TranslationService) {
  return invoke<AiReadiness>("ai_status", { provider: service.provider, baseUrl: service.baseUrl, model: service.model });
}

export type LocalServer = {
  server: "ollama" | "lmstudio";
  baseUrl: string;
  models: string[];
};

export function detectLocalModels() {
  return invoke<LocalServer[]>("detect_local_models");
}

export function listProviderModels(provider: TranslationProvider, baseUrl?: string | null) {
  return invoke<string[]>("list_provider_models", { provider, baseUrl: baseUrl ?? null });
}
