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

export function translateWithPlugin(text: string, direction: string, engine: string, model: string | null) {
  return invoke<string>("translate_with_plugin", { text, direction, engine, model });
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

type StreamOptions = { onChunk?: (piece: string) => void; signal?: AbortSignal };

function invokeStoppable<T>(command: string, args: Record<string, unknown>, { onChunk, signal }: StreamOptions): Promise<T> {
  const requestId = crypto.randomUUID();
  const answered = invoke<T>(command, { ...args, onChunk: new Channel<string>(onChunk), requestId });
  if (!signal) return answered;
  const stop = () => {
    invoke("stop_ai_request", { requestId }).catch((error: unknown) => console.error("Failed to stop an AI request", error));
  };
  if (signal.aborted) stop();
  else signal.addEventListener("abort", stop, { once: true });
  return answered.finally(() => signal.removeEventListener("abort", stop));
}

export type RewriteTask = "summarize" | "polish" | "grammar" | "translate" | "custom";

export function rewriteText(text: string, task: RewriteTask, service: TranslationService, options: { prompt?: string } & StreamOptions = {}) {
  return invokeStoppable<string>("rewrite_text", { text, task, prompt: options.prompt ?? null, ...service }, options);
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

export function askAi(messages: AskMessage[], service: TranslationService, options: { system?: string } & StreamOptions = {}) {
  const turns = messages.map((message) => ({ role: message.role, text: message.text, images: message.images ?? [] }));
  return invokeStoppable<Answer>("ask_ai", { messages: turns, system: options.system ?? null, ...service }, options);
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
