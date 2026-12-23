import { useCallback, useEffect, useRef, useState } from "react";
import type { Annotation, CoverAnnotation } from "../../features/screenshot/annotations";
import type { OcrWord } from "../../features/screenshot/redact";
import { coversFor, translationBlocks, type PicturePixels, type TranslationBlock } from "../../features/screenshot/translateInPlace";
import { translatorV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { hasTranslationSecret, translateText, translateWithPlugin } from "../../features/ai-services/api";
import { isBuiltinTranslationProvider, isLoopbackCustomBaseUrl } from "../../lib/ai-services/providers";
import { loadSettings, reasoningEffortFor, resolvePurposeEngine } from "../../lib/ai-services/storage";
import { unwrapTranslatorError } from "../../utils/aiErrors.mjs";
import { translateBlocksWithAutoDirection } from "../../utils/translationDirection.mjs";

export type InPlaceState = "idle" | "busy" | "shown" | "original";

export type InPlaceDeps = {
  readWords: () => Promise<OcrWord[][]>;
  picture: () => PicturePixels | null;
  add: (covers: readonly CoverAnnotation[]) => void;
  remove: (covers: readonly CoverAnnotation[]) => void;
  notify: (message: string | null) => void;
  errorText: (error: unknown) => string;
  words: { translating: string; nothing: string; notConfigured: string; partial: (count: number, reason: string) => string };
};

async function translateBlocks(blocks: readonly TranslationBlock[]) {
  const settings = loadSettings();
  const { provider, model } = resolvePurposeEngine(settings, "translate");
  const texts = blocks.map((block) => block.text);
  if (!isBuiltinTranslationProvider(provider)) {
    const host = windowServices.onHost(translatorV1);
    const ask = (text: string, direction: string) => host
      ? host.translate({ text, direction, engine: { engine: provider, model } }).then((answer) => answer.text)
      : translateWithPlugin(text, direction, provider, model);
    return translateBlocksWithAutoDirection(texts, settings.direction, (text, resolved) => {
      const direction = settings.direction === "auto" && resolved === "en-zh" ? "auto" : resolved;
      return ask(text, direction).catch((error: unknown) => { throw unwrapTranslatorError(error); });
    });
  }
  const local = provider === "custom" && isLoopbackCustomBaseUrl(settings.customBaseUrl);
  if (!local && !(await hasTranslationSecret(provider))) return null;
  const service = {
    provider,
    baseUrl: provider === "custom" ? settings.customBaseUrl.trim() || null : null,
    model,
    reasoningEffort: reasoningEffortFor(settings, provider, model),
  };
  return translateBlocksWithAutoDirection(texts, settings.direction, (chunk, direction) =>
    translateText(chunk, direction, service),
  );
}

export function useInPlaceTranslation(scope: string, items: readonly Annotation[], deps: InPlaceDeps) {
  const [state, setState] = useState<InPlaceState>("idle");
  const covers = useRef<CoverAnnotation[]>([]);
  const run = useRef(0);
  const latest = useRef(deps);
  latest.current = deps;

  useEffect(() => {
    run.current += 1;
    covers.current = [];
    setState("idle");
  }, [scope]);

  useEffect(() => {
    if (state === "shown" && !covers.current.every((cover) => items.includes(cover))) {
      covers.current = [];
      setState("idle");
    }
  }, [state, items]);

  const toggle = useCallback(() => {
    const { add, remove, readWords, picture, notify, errorText, words } = latest.current;
    if (state === "busy") return;
    if (state === "shown") {
      remove(covers.current);
      setState("original");
      return;
    }
    if (state === "original") {
      add(covers.current);
      setState("shown");
      return;
    }
    const id = ++run.current;
    setState("busy");
    notify(words.translating);
    readWords()
      .then(async (lines) => {
        const blocks = translationBlocks(Array.isArray(lines) ? lines : []);
        if (blocks.length === 0) return { message: words.nothing, made: [] };
        const translated = await translateBlocks(blocks);
        if (!translated) return { message: words.notConfigured, made: [] };
        const { texts, error } = translated;
        const missing = texts.filter((text) => text === null).length;
        const message = missing > 0 ? words.partial(missing, errorText(error)) : null;
        return { message, made: coversFor(blocks, texts.map((text) => text ?? ""), picture()) };
      })
      .then(({ message, made }) => {
        if (id !== run.current) return;
        notify(message);
        covers.current = made;
        if (made.length > 0) add(made);
        setState(made.length > 0 ? "shown" : "idle");
      })
      .catch((error: unknown) => {
        if (id !== run.current) return;
        notify(errorText(error));
        setState("idle");
      });
  }, [state]);

  return { state, toggle };
}
