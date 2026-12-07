import { useCallback, useEffect, useRef, useState } from "react";
import type { Annotation, CoverAnnotation } from "../../features/screenshot/annotations";
import type { OcrWord } from "../../features/screenshot/redact";
import { coversFor, splitTranslation, translationBlocks, type PicturePixels, type TranslationBlock } from "../../features/screenshot/translateInPlace";
import { hasTranslationSecret, translateText } from "../../features/translation/api";
import { isLoopbackCustomBaseUrl } from "../../features/translation/providers";
import { loadSettings, reasoningEffortFor } from "../../features/translation/storage";

export type InPlaceState = "idle" | "busy" | "shown" | "original";

export type InPlaceDeps = {
  readWords: () => Promise<OcrWord[][]>;
  picture: () => PicturePixels | null;
  add: (covers: readonly CoverAnnotation[]) => void;
  remove: (covers: readonly CoverAnnotation[]) => void;
  notify: (message: string | null) => void;
  errorText: (error: unknown) => string;
  words: { translating: string; nothing: string; notConfigured: string };
};

async function translateBlocks(blocks: readonly TranslationBlock[]) {
  const settings = loadSettings();
  const local = settings.provider === "custom" && isLoopbackCustomBaseUrl(settings.customBaseUrl);
  if (!local && !(await hasTranslationSecret(settings.provider))) return null;
  const service = {
    provider: settings.provider,
    baseUrl: settings.provider === "custom" ? settings.customBaseUrl.trim() || null : null,
    model: settings.models[settings.provider]?.trim() || null,
    reasoningEffort: reasoningEffortFor(settings, settings.provider, settings.models[settings.provider]),
  };
  const texts = blocks.map((block) => block.text);
  const together = splitTranslation(texts.length, await translateText(texts.join("\n"), settings.direction, service));
  if (together) return together;
  return Promise.all(texts.map((text) => translateText(text, settings.direction, service).then((result) => result.replace(/\s*\n\s*/g, " ").trim())));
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
        return { message: null, made: coversFor(blocks, translated, picture()) };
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
