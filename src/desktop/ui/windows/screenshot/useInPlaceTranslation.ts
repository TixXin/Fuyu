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

export type InPlaceState = "idle" | "busy" | "shown" | "partial" | "original";

export type InPlaceDeps = {
  readWords: () => Promise<OcrWord[][]>;
  picture: () => PicturePixels | null;
  add: (covers: readonly CoverAnnotation[]) => void;
  remove: (covers: readonly CoverAnnotation[]) => void;
  notify: (message: string | null) => void;
  errorText: (error: unknown) => string;
  words: { translating: string; nothing: string; notConfigured: string; partial: (count: number, reason: string) => string };
};

type Part = { block: TranslationBlock; cover: CoverAnnotation | null; missing: boolean };

const coversOf = (parts: readonly Part[]) => parts.flatMap((part) => part.cover ?? []);

function stateOf(parts: readonly Part[]): InPlaceState {
  if (coversOf(parts).length === 0) return "idle";
  return parts.some((part) => part.missing) ? "partial" : "shown";
}

async function translateBlocks(blocks: readonly TranslationBlock[], wanted: () => boolean) {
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
    }, { wanted });
  }
  const local = provider === "custom" && isLoopbackCustomBaseUrl(settings.customBaseUrl);
  if (!local && !(await hasTranslationSecret(provider))) return null;
  const service = {
    provider,
    baseUrl: provider === "custom" ? settings.customBaseUrl.trim() || null : null,
    model,
    reasoningEffort: reasoningEffortFor(settings, provider, model),
  };
  return translateBlocksWithAutoDirection(texts, settings.direction, (chunk, direction) => translateText(chunk, direction, service), {
    wanted,
    parallel: local ? 1 : undefined,
  });
}

export function useInPlaceTranslation(scope: string, items: readonly Annotation[], deps: InPlaceDeps) {
  const [state, setState] = useState<InPlaceState>("idle");
  const parts = useRef<Part[]>([]);
  const run = useRef(0);
  const latest = useRef(deps);
  latest.current = deps;

  useEffect(() => {
    run.current += 1;
    parts.current = [];
    setState("idle");
    return () => {
      run.current += 1;
    };
  }, [scope]);

  useEffect(() => {
    if (state !== "shown" && state !== "partial") return;
    const gone = ({ cover }: Part) => cover !== null && !items.includes(cover);
    if (!parts.current.some(gone)) return;
    parts.current = parts.current.map((part) => (gone(part) ? { ...part, cover: null, missing: true } : part));
    setState(stateOf(parts.current));
  }, [state, items]);

  const toggle = useCallback(() => {
    const { add, remove, readWords, picture, notify, errorText, words } = latest.current;
    if (state === "busy") return;
    if (state === "shown") {
      remove(coversOf(parts.current));
      setState("original");
      return;
    }
    if (state === "original") {
      add(coversOf(parts.current));
      setState("shown");
      return;
    }
    const id = ++run.current;
    const wanted = () => id === run.current;
    const again = state === "partial";
    if (!again) parts.current = [];
    setState("busy");
    notify(words.translating);
    const read = async () => {
      if (again) return parts.current.filter((part) => part.missing).map((part) => part.block);
      const lines = await readWords();
      return translationBlocks(Array.isArray(lines) ? lines : []);
    };
    const settle = (message: string | null) => {
      if (!wanted()) return;
      notify(message);
      setState(stateOf(parts.current));
    };
    read()
      .then(async (blocks) => {
        if (blocks.length === 0) return words.nothing;
        const translated = await translateBlocks(blocks, wanted);
        if (!wanted()) return null;
        if (!translated) return words.notConfigured;
        const { texts, error } = translated;
        const pixels = picture();
        const made = blocks.map((block, index) => ({
          block,
          cover: coversFor([block], [texts[index] ?? ""], pixels)[0] ?? null,
          missing: texts[index] === null,
        }));
        parts.current = [...parts.current.filter((part) => !part.missing), ...made];
        const covers = coversOf(made);
        if (covers.length > 0) add(covers);
        const left = made.filter((part) => part.missing).length;
        return left > 0 ? words.partial(left, errorText(error)) : null;
      })
      .then(settle, (error: unknown) => settle(errorText(error)));
  }, [state]);

  return { state, toggle };
}
