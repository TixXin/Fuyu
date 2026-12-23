import { aiV1, translatorV1, type EngineChoice, type TranslationEngine } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { isNativeError } from "../../../i18n/nativeError";
import { askAi, getAiStatus, hasTranslationSecret, rewriteText, translateText, type TranslationService } from "../api";
import { isBuiltinTranslationProvider, isLoopbackCustomBaseUrl, TRANSLATION_PROVIDERS, translationEngines, type BuiltinTranslationProvider } from "../../../lib/ai-services/providers";
import { canSeeImages, loadSettings, reasoningEffortFor, resolvePurposeEngine, type AiPurpose } from "../../../lib/ai-services/storage";
import { fromRust } from "../../../utils/aiErrors.mjs";
import { translateWithEngineDirection } from "../../../utils/translationDirection.mjs";
import { OWNER } from "./owner.ts";

function chosenEngine(engine: EngineChoice | undefined, purpose: AiPurpose): { id: TranslationEngine; model: string | null } {
  if (engine) return { id: engine.engine, model: engine.model?.trim() || null };
  const chosen = resolvePurposeEngine(loadSettings(), purpose);
  return { id: chosen.provider, model: chosen.model };
}

function builtinService(id: BuiltinTranslationProvider, model: string | null): TranslationService {
  const settings = loadSettings();
  return {
    provider: id,
    baseUrl: id === "custom" ? settings.customBaseUrl.trim() || null : null,
    model,
    reasoningEffort: reasoningEffortFor(settings, id, model),
  };
}

function serviceError(error: unknown) {
  if (!isNativeError(error)) return fromRust({ code: undefined, message: error instanceof Error ? error.message : String(error) });
  return fromRust({ code: error.code, message: error.message, data: { args: error.args, detail: error.detail } });
}

function failed(error: unknown): never {
  throw serviceError(error);
}

const HOST_LIST_MS = 3000;

function hostTranslator(engine: string) {
  const host = windowServices.onHost(translatorV1);
  if (!host) throw Object.assign(new Error(`translation engine ${engine} comes from a plugin, and the plugin host is not connected`), { code: "not-ready" });
  return host;
}

async function hostEngines() {
  const listed = await windowServices.onHost(translatorV1)?.engines(undefined, { timeoutMs: HOST_LIST_MS }).catch(() => null);
  return (listed?.engines ?? []).filter(({ engine }) => !isBuiltinTranslationProvider(engine) && !translationEngines.has(engine));
}

const provider = windowServices.provide(translatorV1, {
  translate: async ({ text, direction, engine }) => {
    const chosen = chosenEngine(engine, "translate");
    const custom = translationEngines.get(chosen.id);
    const resolvedDirection = direction ?? loadSettings().direction;
    if (custom) {
      let engineId: TranslationEngine = chosen.id;
      const translated = await translateWithEngineDirection(text, resolvedDirection, async (chunk, dir) => {
        const answer = await custom.translate({ text: chunk, direction: dir, model: chosen.model });
        engineId = answer.engine;
        return answer.text;
      });
      return { text: translated, engine: engineId };
    }
    if (!isBuiltinTranslationProvider(chosen.id)) {
      return hostTranslator(chosen.id).translate({ text, direction: resolvedDirection, engine: { engine: chosen.id, model: chosen.model } });
    }
    const service = builtinService(chosen.id, chosen.model);
    return { text: await translateText(text, resolvedDirection, service).catch(failed), engine: service.provider };
  },
  rewrite: async ({ text, task, prompt, engine }, caller) => {
    const chosen = chosenEngine(engine, "ask");
    const custom = translationEngines.get(chosen.id);
    if (custom) {
      if (!custom.rewrite) {
        throw Object.assign(new Error(`translation engine ${custom.engine} does not support rewrite`), { code: "unsupported" });
      }
      return custom.rewrite({ text, task, prompt: prompt ?? null, model: chosen.model }, caller);
    }
    if (!isBuiltinTranslationProvider(chosen.id)) {
      return hostTranslator(chosen.id).rewrite({ text, task, prompt, engine: { engine: chosen.id, model: chosen.model } }, { onProgress: (chunk) => caller.progress(chunk) });
    }
    const service = builtinService(chosen.id, chosen.model);
    const onChunk = (piece: string) => caller.progress({ piece });
    return { text: await rewriteText(text, task, service, { prompt, onChunk, signal: caller.signal }).catch(failed), engine: service.provider };
  },
  engines: async () => {
    const customAddress = loadSettings().customBaseUrl;
    const [builtins, extra, fromPlugins] = await Promise.all([
      Promise.all(TRANSLATION_PROVIDERS.map(async (engine) => {
        const stored = await hasTranslationSecret(engine).catch(failed);
        return { engine, hasSecret: stored || (engine === "custom" && isLoopbackCustomBaseUrl(customAddress)) };
      })),
      translationEngines.entries(),
      hostEngines(),
    ]);
    return { engines: [...builtins, ...extra, ...fromPlugins] };
  },
}, { owner: OWNER });

windowServices.provide(aiV1, {
  ask: async ({ messages, system, engine }, caller) => {
    const hasImages = messages.some((message) => Array.isArray(message.images) && message.images.length > 0);
    const chosen = chosenEngine(engine, hasImages ? "vision" : "ask");
    if (!isBuiltinTranslationProvider(chosen.id)) {
      throw Object.assign(new Error(`translation engine ${chosen.id} does not support ask`), { code: "unsupported" });
    }
    const service = builtinService(chosen.id, chosen.model);
    const turns = messages.map((message) => ({ role: message.role, text: message.text ?? "", images: message.images }));
    const onChunk = (piece: string) => caller.progress({ piece });
    return askAi(turns, service, { system, onChunk, signal: caller.signal }).catch(failed);
  },
  status: async ({ engine }) => {
    const chosen = chosenEngine(engine, "ask");
    if (!isBuiltinTranslationProvider(chosen.id)) return { engine: chosen.id, ready: false, local: false, images: false };
    const readiness = await getAiStatus(builtinService(chosen.id, chosen.model)).catch(failed);
    return { ...readiness, images: canSeeImages(loadSettings(), chosen.id, chosen.model) };
  },
}, { owner: OWNER });

translationEngines.subscribe(() => {
  provider.emit("changed", {});
});
