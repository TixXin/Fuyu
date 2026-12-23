import { useErrorText, useTranslation } from "../../i18n";
import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { ArrowLeftRight, ArrowRight, Check, Clipboard, Copy, Grip, Languages, LoaderCircle, Settings2, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { hideTranslationWindow, listenTranslationWindowOpened, readTranslationClipboard, setTranslationShortcut } from "../../features/translation/api";
import { LanguageMenu, type LanguageOption } from "../../features/translation/LanguageMenu";
import {
  TRANSLATION_LANGUAGES,
  changeSourceLanguage,
  changeTargetLanguage,
  parseDirection,
  swapDirection,
  type SourceLanguage,
  type TargetLanguage,
} from "../../lib/ai-services/languages";
import { resolvePurposeEngine } from "../../lib/ai-services/storage";
import { takeTranslationHandoff } from "../../lib/translation-handoff/storage";
import { useTranslationSettings } from "../../lib/ai-services/useTranslationSettings";
import { useAiServiceSync } from "../../features/ai-services/useAiServiceSync";
import { useTranslatorEngines } from "../../features/ai-services/useTranslatorEngines";
import { attachWindowHostServices } from "../../features/plugin-kernel/hostServicesProxy";
import { useWindowAccent } from "../../lib/theme/useWindowAccent";
import { useWindowLight } from "../../lib/theme/useWindowLight";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import { openSettingsWindow } from "../settings/api";
import { useAutoTranslate } from "../../features/translation/useAutoTranslate";
import { useTranslationRequest } from "../../features/translation/useTranslationRequest";
import { shortcutLabel } from "../../lib/shortcut/shortcut";
import { IconButtonTooltip } from "../../components/IconButtonTooltip";
import "./TranslationWindow.css";
import { isImeKey } from "../../lib/imeKey";

export function TranslationWindow() {
  const t = useTranslation();
  const errorText = useErrorText();
  const [settings, setSettings] = useTranslationSettings();
  useAiServiceSync(settings.customBaseUrl);
  useEffect(() => attachWindowHostServices("translation"), []);
  useWindowAccent();
  useWindowSkin();
  const light = useWindowLight();
  const [input, setInput] = useState("");
  const [clipboardPreview, setClipboardPreview] = useState("");
  const [output, setOutput] = useState("");
  const [error, setError] = useState("");
  const [shortcutError, setShortcutError] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  const [secretCheck, setSecretCheck] = useState(0);
  const [didCopy, setDidCopy] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const focusFrameRef = useRef<number | null>(null);
  const requestId = useRef(0);
  const clipboardRequestId = useRef(0);
  const pasteOnOpenRef = useRef(settings.pasteClipboardOnOpen);
  const skipAutoSource = useRef<string | null>(null);
  const clipboardPreviewRef = useRef(clipboardPreview);
  pasteOnOpenRef.current = settings.pasteClipboardOnOpen;
  clipboardPreviewRef.current = clipboardPreview;
  const inputLength = Array.from(input).length;
  const { source, target } = parseDirection(settings.direction);
  const swapped = swapDirection(settings.direction);
  const sourceOptions = useMemo<LanguageOption<SourceLanguage>[]>(() => [
    { value: "auto", label: t.translator.auto },
    ...TRANSLATION_LANGUAGES.map((code) => ({ value: code, label: t.translator.languages[code] })),
  ], [t.translator]);
  const targetOptions = useMemo<LanguageOption<TargetLanguage>[]>(() => [
    { value: "auto", label: t.translator.bilingual },
    ...TRANSLATION_LANGUAGES.map((code) => ({ value: code, label: t.translator.languages[code] })),
  ], [t.translator]);
  const effective = resolvePurposeEngine(settings, "translate");
  const { hasSecret, error: engineError, providerLabel: providerTitle, defaultModel } = useTranslatorEngines(effective.provider, true, secretCheck, settings.customBaseUrl);

  useEffect(() => {
    if (engineError) setError(engineError);
  }, [engineError]);
  useEffect(() => {
    void setTranslationShortcut(settings.shortcut)
      .then(() => setShortcutError(""))
      .catch((failure) => setShortcutError(errorText(failure)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const readClipboard = useCallback(async (intoInput: boolean, isUserPaste: boolean) => {
    const currentId = ++clipboardRequestId.current;
    try {
      const text = await readTranslationClipboard(!isUserPaste);
      if (currentId !== clipboardRequestId.current) return;
      setClipboardPreview(text ?? "");
      if (!text) {
        if (isUserPaste) setError(t.translator.emptyClipboard);
        return;
      }
      if (intoInput) {
        setInput(text);
        setError("");
        setDidCopy(false);
        inputRef.current?.focus();
      }
    } catch (failure) {
      if (currentId === clipboardRequestId.current) setError(errorText(failure));
    }
  }, [t, errorText]);

  const pasteLatestClipboard = useCallback(() => readClipboard(true, true), [readClipboard]);

  const handleOpened = useCallback(() => {
    requestId.current += 1;
    setError("");
    setDidCopy(false);
    setIsLoading(false);
    setSecretCheck((value) => value + 1);
    setClipboardPreview("");
    const handoff = takeTranslationHandoff();
    if (handoff) {
      setInput(handoff.source);
      setOutput(handoff.output);
      skipAutoSource.current = handoff.output ? handoff.source.trim() : null;
      void readClipboard(false, false);
    } else {
      setInput("");
      setOutput("");
      skipAutoSource.current = null;
      void readClipboard(pasteOnOpenRef.current, false);
    }
    if (focusFrameRef.current !== null) window.cancelAnimationFrame(focusFrameRef.current);
    focusFrameRef.current = window.requestAnimationFrame(() => {
      focusFrameRef.current = null;
      inputRef.current?.focus({ preventScroll: true });
    });
  }, [readClipboard]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let didCancel = false;
    void listenTranslationWindowOpened(handleOpened)
      .then((nextUnlisten) => {
        if (didCancel) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for translation window open", error));
    void getCurrentWindow()
      .isVisible()
      .then((visible) => {
        if (!didCancel && visible) handleOpened();
      })
      .catch((error: unknown) => console.error("Failed to check translation window visibility", error));
    return () => {
      didCancel = true;
      unlisten?.();
      if (focusFrameRef.current !== null) {
        window.cancelAnimationFrame(focusFrameRef.current);
        focusFrameRef.current = null;
      }
    };
  }, [handleOpened]);

  useEffect(() => {
    const handleTab = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Tab" || isImeKey(event) || event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return;
      if (document.activeElement !== inputRef.current) return;
      if (inputRef.current?.value || !clipboardPreviewRef.current) return;
      event.preventDefault();
      event.stopPropagation();
      void pasteLatestClipboard();
    };
    window.addEventListener("keydown", handleTab, true);
    return () => window.removeEventListener("keydown", handleTab, true);
  }, [pasteLatestClipboard]);

  const noteAutoSource = useCallback(() => {
    skipAutoSource.current = input.trim();
  }, [input]);
  const { submit, handleInputKeyDown, copyResult, clearSource } = useTranslationRequest({
    input,
    settings,
    output,
    requestId,
    inputRef,
    setInput,
    setOutput,
    setError,
    setIsLoading,
    setDidCopy,
    onStart: noteAutoSource,
  });
  const model = effective.model || defaultModel;
  const providerLabel = model ? `${providerTitle} · ${model}` : providerTitle;
  const autoTranslateKey = `${settings.direction}\0${effective.provider}\0${settings.customBaseUrl}\0${effective.model ?? ""}`;
  useAutoTranslate(settings.autoTranslate && hasSecret && !isLoading, input, autoTranslateKey, skipAutoSource, submit);

  const openSettings = () => openSettingsWindow("translation");
  const close = useCallback(() => { requestId.current += 1; clipboardRequestId.current += 1; void hideTranslationWindow(); }, []);
  useEffect(() => {
    const handleEscape = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape" || isImeKey(event) || event.defaultPrevented) return;
      event.preventDefault();
      close();
    };
    window.addEventListener("keydown", handleEscape);
    return () => window.removeEventListener("keydown", handleEscape);
  }, [close]);
  const startWindowDrag = (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0 || (event.target as HTMLElement).closest("button")) return;
    void getCurrentWindow().startDragging().catch((failure) => console.error("Cannot drag translation window", failure));
  };
  const startResize = (event: PointerEvent<HTMLDivElement>, direction: "East" | "South" | "SouthEast") => {
    if (event.button !== 0) return;
    event.stopPropagation();
    void getCurrentWindow().startResizeDragging(direction)
      .catch((failure) => console.error("Cannot resize translation window", failure));
  };

  return (
    <main className={`translation-stage${light ? " island-light" : ""}`}>
      <IconButtonTooltip scope="body" />
      <section className="translation-window" aria-label={t.translator.label}>
        <header className="translation-window__header" onPointerDown={startWindowDrag}>
          <span className="translation-window__mark" aria-hidden="true"><Languages size={18} /></span>
          <div className="translation-window__heading"><h1>{t.translator.title}</h1></div>
          {settings.shortcut && <kbd className="translation-window__shortcut">{shortcutLabel(settings.shortcut)}</kbd>}
          <div className="translation-window__actions">
            <button type="button" aria-label={t.translator.settings} onClick={openSettings}><Settings2 size={18} aria-hidden="true" /></button>
            <button type="button" aria-label={t.translator.closeLabel} onClick={close}><X size={18} aria-hidden="true" /></button>
          </div>
        </header>

        <div className="translation-window__toolbar">
          <div className="translation-window__languages">
            <LanguageMenu
              id="translation-direction"
              buttonClassName="translation-window__lang"
              ariaLabel={t.translator.sourceLanguage}
              value={source}
              options={sourceOptions}
              disabled={isLoading}
              menuWidth={196}
              onChange={(next) => setSettings((current) => ({ ...current, direction: changeSourceLanguage(current.direction, next) }))}
            />
            <button
              type="button"
              className="translation-window__swap"
              disabled={isLoading || !swapped}
              onClick={() => { if (swapped) setSettings((current) => ({ ...current, direction: swapped })); }}
              aria-label={t.translator.swapLanguages}
            >
              {swapped ? <ArrowLeftRight size={15} aria-hidden="true" /> : <ArrowRight size={15} aria-hidden="true" />}
            </button>
            <LanguageMenu
              id="translation-target"
              buttonClassName="translation-window__lang"
              ariaLabel={t.translator.targetLanguage}
              value={target}
              options={targetOptions}
              disabled={isLoading}
              menuWidth={196}
              onChange={(next) => setSettings((current) => ({ ...current, direction: changeTargetLanguage(current.direction, next) }))}
            />
          </div>
          <span className="translation-window__provider">{providerLabel}</span>
        </div>
        <div className="translation-window__content">
          <section className="translation-window__panel translation-window__source">
            <div className="translation-window__panel-heading">
              <h2 id="translation-source-label">{t.translator.source}</h2>
              <div className="translation-window__source-actions">
                <span className={inputLength > 5000 ? "translation-window__error" : ""}>{inputLength.toLocaleString()} / 5,000</span>
                {(input || output) && <button type="button" className="translation-window__icon-button" onClick={clearSource} aria-label={t.translator.clearSource}><X size={14} aria-hidden="true" /></button>}
              </div>
            </div>
            <textarea id="translation-input" aria-labelledby="translation-source-label" ref={inputRef} value={input} onChange={(event) => { setInput(event.target.value); setError(""); setDidCopy(false); }} onKeyDown={handleInputKeyDown} placeholder={t.translator.placeholder} />
            {!input && clipboardPreview && <button type="button" className="translation-window__clipboard" onClick={() => void pasteLatestClipboard()}><Clipboard size={14} aria-hidden="true" /><span>{t.translator.clipboard(clipboardPreview.slice(0, 120))}</span><kbd>Tab</kbd></button>}
          </section>
          <section className="translation-window__panel translation-window__target" aria-busy={isLoading} aria-labelledby="translation-result-label">
            <div className="translation-window__panel-heading"><h2 id="translation-result-label">{t.translator.result}</h2><button type="button" className="translation-window__copy" onClick={() => void copyResult()} disabled={!output} aria-label={t.translator.copy}>{didCopy ? <><Check size={14} aria-hidden="true" /><span>{t.translator.copied}</span></> : <Copy size={15} aria-hidden="true" />}</button></div>
            <div className={`translation-window__result ${output ? "translation-window__result--filled" : ""}`} aria-live="polite">{output || <span className="translation-window__empty-result">{isLoading && <LoaderCircle className="translation-window__spinner" size={16} aria-hidden="true" />}{isLoading ? t.translator.loading : t.translator.emptyResult}</span>}</div>
          </section>
        </div>
        <footer className="translation-window__footer">
          <div className="translation-window__footer-info">{error || shortcutError ? <span className="translation-window__error" role="alert">{error || shortcutError}</span> : !hasSecret ? <button type="button" className="translation-window__setup" onClick={() => openSettingsWindow("aiServices")}>{t.translator.configureSecret}</button> : <span>{t.translator.enterHint}</span>}</div>
          <button type="button" className="translation-window__primary translation-window__translate" onClick={() => void submit()} disabled={isLoading}>{isLoading ? t.translator.loading : t.translator.translate} {!isLoading && <ArrowRight size={15} aria-hidden="true" />}</button>
        </footer>
        <div className="translation-window__resize translation-window__resize--east" onPointerDown={(event) => startResize(event, "East")} aria-hidden="true" />
        <div className="translation-window__resize translation-window__resize--south" onPointerDown={(event) => startResize(event, "South")} aria-hidden="true" />
        <div className="translation-window__resize translation-window__resize--corner" onPointerDown={(event) => startResize(event, "SouthEast")} aria-hidden="true"><Grip size={12} /></div>
      </section>
    </main>
  );
}
