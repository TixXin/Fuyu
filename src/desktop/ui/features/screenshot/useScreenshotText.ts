import { translatorV1 } from "@fuyu/plugin-services";
import { useEffect, useState } from "react";
import { useErrorText, useTranslation } from "../../i18n";
import { loadSettings } from "../../lib/ai-services/storage";
import { isMacOS } from "../../lib/platform";
import { saveTranslationHandoff } from "../../lib/translation-handoff/storage";
import { planAutoTranslation, translateWithAutoDirection } from "../../utils/translationDirection.mjs";
import { windowServices } from "../plugin-kernel/services";
import { getOcrLanguageStatus, listenScreenshotText, listenScreenshotTranslate, listenScreenshotUndelivered } from "./api";
import { looksEnglish } from "./ocrLanguage.ts";
import { serviceFailed } from "./serviceErrors";

const PEEK_MS = 8_000;
const translator = windowServices.get(translatorV1);
let warnedWeakEnglish = false;

function oneLine(text: string) {
  return text.replace(/\s+/g, " ").trim();
}

export function useScreenshotText() {
  const t = useTranslation();
  const errorText = useErrorText();
  const [peek, setPeek] = useState<string | null>(null);

  useEffect(() => {
    let didCancel = false;
    let request = 0;
    let timer = 0;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (didCancel ? stop() : stops.push(stop));

    const show = (id: number, line: string) => {
      if (didCancel || id !== request) return;
      setPeek(line);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (id === request) setPeek(null);
      }, PEEK_MS);
    };

    const showEmpty = (id: number, line: string) => {
      show(id, line);
      if (isMacOS) return;
      getOcrLanguageStatus().then(
        (status) => {
          if (status?.installed.length === 0) show(id, t.screenshot.noTextLanguage);
        },
        (error: unknown) => console.error("Failed to read the text recognition languages", error),
      );
    };

    const failed = (error: unknown) => {
      if ((error as { code?: unknown } | null)?.code === "no-secret") return t.translator.configureSecret;
      return oneLine(serviceFailed(error, t.screenshot.translateOff, errorText));
    };

    void listenScreenshotText((event) => {
      const text = event.payload.trim();
      const id = ++request;
      if (!text) {
        showEmpty(id, t.screenshot.noText);
        return;
      }
      saveTranslationHandoff(text, "");
      show(id, t.screenshot.textCopied(oneLine(text)));
      if (warnedWeakEnglish || !looksEnglish(text)) return;
      getOcrLanguageStatus().then(
        (status) => {
          if (!status?.latinMissing || warnedWeakEnglish || didCancel || id !== request) return;
          warnedWeakEnglish = true;
          show(id, t.screenshot.textCopiedWeakEnglish);
        },
        (error: unknown) => console.error("Failed to read the text recognition languages", error),
      );
    }).then(keep).catch((error: unknown) => console.error("Failed to listen for screenshot text", error));

    void listenScreenshotUndelivered(({ payload }) => {
      const text = payload.text?.trim();
      if (text) saveTranslationHandoff(text, "");
      show(++request, t.screenshot.undelivered[payload.missed](payload.kept));
    }).then(keep).catch((error: unknown) => console.error("Failed to listen for undelivered screenshots", error));

    void listenScreenshotTranslate((payload) => {
      const text = payload.trim();
      const id = ++request;
      if (!text) {
        showEmpty(id, t.translator.nothingToTranslate);
        return;
      }
      const settings = loadSettings();
      const plan = settings.direction === "auto" ? planAutoTranslation(text) : null;
      const requestTranslation = plan && plan.mode === "split"
        ? translateWithAutoDirection(text, "auto", (chunk, direction) =>
            translator.translate({ text: chunk, direction: direction === "en-zh" ? "auto" : direction }).then((answer) => answer.text),
          ).then((translated) => ({ text: translated }))
        : translator.translate({ text });
      requestTranslation.then(
        (answer) => {
          saveTranslationHandoff(text, answer.text);
          show(id, oneLine(answer.text));
        },
        (error: unknown) => {
          saveTranslationHandoff(text, "");
          show(id, failed(error));
        },
      );
    }).then(keep).catch((error: unknown) => console.error("Failed to listen for screenshot translation", error));

    return () => {
      didCancel = true;
      stops.forEach((stop) => stop());
      window.clearTimeout(timer);
    };
  }, [t, errorText]);

  return peek;
}
