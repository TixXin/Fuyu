import { translatorV1 } from "@fuyu/plugin-services";
import { useEffect, useState } from "react";
import { useErrorText, useTranslation } from "../../i18n";
import { windowServices } from "../plugin-kernel/services";
import { listenTranslationSelection, listenTranslationSelectionBlocked } from "./api";
import { isLoopbackCustomBaseUrl } from "../../lib/ai-services/providers";
import { loadSettings, resolvePurposeEngine } from "../../lib/ai-services/storage";
import { saveTranslationHandoff } from "../../lib/translation-handoff/storage";
import { unwrapTranslatorError } from "../../utils/aiErrors.mjs";

const translator = windowServices.get(translatorV1);
const PEEK_MS = 8_000;

function oneLine(text: string) {
  return text.replace(/\s+/g, " ").trim();
}

export function useQuickTranslation(enabled: boolean) {
  const t = useTranslation();
  const errorText = useErrorText();
  const [peek, setPeek] = useState<string | null>(null);

  useEffect(() => {
    if (!enabled) {
      setPeek(null);
      return;
    }

    let didCancel = false;
    const unlisten: (() => void)[] = [];
    let request = 0;
    let timer = 0;

    const show = (id: number, line: string) => {
      if (didCancel || id !== request || !line) return;
      setPeek(line);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (id === request) setPeek(null);
      }, PEEK_MS);
    };

    const keepForPanel = (id: number, source: string, output: string) => {
      if (id === request) saveTranslationHandoff(source, output);
    };

    const keep = (stop: () => void) => {
      if (didCancel) stop();
      else unlisten.push(stop);
    };
    const reportListenFailure = (error: unknown) => console.error("Failed to listen for selection translation", error);

    void listenTranslationSelectionBlocked((reason) => {
      window.clearTimeout(timer);
      show(++request, reason === "unsaved" ? t.translator.selectionUnsaved : t.translator.selectionElevated);
    }).then(keep).catch(reportListenFailure);

    void listenTranslationSelection((event) => {
      const text = event.payload.trim();
      const id = ++request;
      window.clearTimeout(timer);
      if (!text) {
        show(id, t.translator.nothingToTranslate);
        return;
      }
      const settings = loadSettings();
      const { provider, model } = resolvePurposeEngine(settings, "translate");
      const localCustom = provider === "custom" && isLoopbackCustomBaseUrl(settings.customBaseUrl);
      const checkReady = localCustom
        ? Promise.resolve(true)
        : translator.engines().then((result) => {
            const list = Array.isArray(result?.engines) ? result.engines : [];
            const match = list.find((item) => item.engine === provider);
            return match ? match.hasSecret === true : true;
          });
      void checkReady
        .then(async (saved) => {
          if (!saved) {
            keepForPanel(id, text, "");
            show(id, t.translator.configureSecret);
            return;
          }
          const result = await translator.translate({
            text,
            direction: settings.direction,
            engine: {
              engine: provider,
              model,
            },
          });
          keepForPanel(id, text, result.text);
          show(id, oneLine(result.text));
        })
        .catch((error) => {
          keepForPanel(id, text, "");
          show(id, oneLine(errorText(unwrapTranslatorError(error))));
        });
    }).then(keep).catch(reportListenFailure);

    return () => {
      didCancel = true;
      unlisten.forEach((stop) => stop());
      window.clearTimeout(timer);
      setPeek(null);
    };
  }, [enabled, t, errorText]);

  return peek;
}
