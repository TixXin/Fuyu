import { useCallback, useEffect, useMemo, useRef, useSyncExternalStore, type MouseEvent } from "react";
import { ArrowLeftRight, ArrowRight, Check, Clipboard, Copy, X } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { readTranslationClipboard } from "./api";
import {
  TRANSLATION_LANGUAGES,
  changeSourceLanguage,
  changeTargetLanguage,
  parseDirection,
  swapDirection,
  type Direction,
  type SourceLanguage,
  type TargetLanguage,
} from "../../lib/ai-services/languages";
import { LanguageMenu, type LanguageOption } from "./LanguageMenu";
import { resolvePurposeEngine } from "../../lib/ai-services/storage";
import { takeTranslationHandoff } from "../../lib/translation-handoff/storage";
import { useAutoTranslate } from "./useAutoTranslate";
import { useTranslationRequest } from "./useTranslationRequest";
import { useTranslationSettings } from "../../lib/ai-services/useTranslationSettings";
import { useTranslationEngineStatus } from "./useTranslationEngineStatus";
import {
  getPanelDraft,
  panelRequestId,
  subscribePanelDraft,
  updatePanelDraft,
} from "./panelDraft";
import "./TranslationPanel.css";
import { isMacOS } from "../../lib/platform";

export function TranslationPanel({ isOpen, onOpenSettings }: { isOpen: boolean; onOpenSettings: () => void }) {
  const t = useTranslation();
  const errorText = useErrorText();
  const [settings, setSettings] = useTranslationSettings();
  const draft = useSyncExternalStore(subscribePanelDraft, getPanelDraft, getPanelDraft);
  const { input, output, error, isLoading, didCopy } = draft;
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const skipAutoSource = useRef<string | null>(draft.output.trim() ? draft.input.trim() : null);
  const latest = useRef({ input, output, pasteOnOpen: settings.pasteClipboardOnOpen });
  latest.current = { input, output, pasteOnOpen: settings.pasteClipboardOnOpen };
  const text = t.translator;
  const { source, target } = parseDirection(settings.direction);
  const swapped = swapDirection(settings.direction);
  const effective = resolvePurposeEngine(settings, "translate");
  const { hasSecret, error: engineError, providerLabel: providerName, defaultModel } = useTranslationEngineStatus(effective.provider, isOpen, settings.customBaseUrl);
  const model = effective.model || defaultModel;

  const setInput = useCallback((value: string) => updatePanelDraft({ input: value }), []);
  const setOutput = useCallback((value: string) => updatePanelDraft({ output: value }), []);
  const setError = useCallback((value: string) => updatePanelDraft({ error: value }), []);
  const setIsLoading = useCallback((value: boolean) => updatePanelDraft({ isLoading: value }), []);
  const setDidCopy = useCallback((value: boolean) => updatePanelDraft({ didCopy: value }), []);

  useEffect(() => {
    if (!engineError) return;
    setError(engineError);
    return () => { if (getPanelDraft().error === engineError) setError(""); };
  }, [engineError, setError]);

  const fillSource = useCallback((nextSource: string, result: string) => {
    panelRequestId.current += 1;
    updatePanelDraft({
      input: nextSource,
      output: result,
      error: "",
      didCopy: false,
      isLoading: false,
    });
    skipAutoSource.current = result ? nextSource.trim() : null;
  }, []);

  useEffect(() => {
    if (!isOpen) return;
    let didCancel = false;
    const handoff = takeTranslationHandoff();
    if (handoff) fillSource(handoff.source, handoff.output);
    else if (latest.current.pasteOnOpen && !latest.current.input.trim() && !latest.current.output.trim()) {
      void readTranslationClipboard(true)
        .then((clip) => {
          if (!didCancel && clip && !latest.current.input.trim() && !latest.current.output.trim()) {
            fillSource(clip, "");
          }
        })
        .catch(() => {});
    }
    const frame = window.requestAnimationFrame(() => inputRef.current?.focus({ preventScroll: true }));
    return () => { didCancel = true; window.cancelAnimationFrame(frame); };
  }, [fillSource, isOpen]);

  const paste = async () => {
    try {
      const clip = await readTranslationClipboard(false);
      if (clip) fillSource(clip, "");
      else setError(t.translator.emptyClipboard);
      inputRef.current?.focus({ preventScroll: true });
    } catch (failure) { setError(errorText(failure)); }
  };

  const noteAutoSource = useCallback(() => { skipAutoSource.current = input.trim(); }, [input]);
  const { submit, handleInputKeyDown, copyResult, clearSource } = useTranslationRequest({
    input, settings, output, requestId: panelRequestId, inputRef, setInput, setOutput, setError, setIsLoading, setDidCopy,
    onStart: noteAutoSource,
  });
  const autoTranslateKey = `${settings.direction}\0${effective.provider}\0${settings.customBaseUrl}\0${effective.model ?? ""}`;
  useAutoTranslate(isOpen && settings.autoTranslate && hasSecret && !isLoading, input, autoTranslateKey, skipAutoSource, submit);

  const focusSource = (event: MouseEvent<HTMLDivElement>) => {
    if (event.button !== 0 || (event.target instanceof Element && event.target.closest("button, textarea, select"))) return;
    event.preventDefault();
    inputRef.current?.focus({ preventScroll: true });
  };
  const setDirection = (direction: Direction) => setSettings((current) => ({ ...current, direction }));
  const sourceOptions = useMemo<LanguageOption<SourceLanguage>[]>(() => [
    { value: "auto", label: text.dirAuto },
    ...TRANSLATION_LANGUAGES.map((code) => ({ value: code, label: text.languages[code] })),
  ], [text]);
  const targetOptions = useMemo<LanguageOption<TargetLanguage>[]>(() => [
    { value: "auto", label: text.autoTarget },
    ...TRANSLATION_LANGUAGES.map((code) => ({ value: code, label: text.languages[code] })),
  ], [text]);
  const count = [...input].length;
  const hasContent = Boolean(input || output);

  return (
    <div className="translation-panel">
      <div className="translation-panel__bar">
        <div className="translation-panel__languages">
          <LanguageMenu
            buttonClassName="translation-panel__lang"
            ariaLabel={text.sourceLanguage}
            value={source}
            options={sourceOptions}
            disabled={isLoading}
            onChange={(next) => setDirection(changeSourceLanguage(settings.direction, next))}
          />
          <button
            type="button"
            className="translation-panel__swap"
            disabled={isLoading || !swapped}
            onClick={() => { if (swapped) setDirection(swapped); }}
            aria-label={text.swapLanguages}
            title={text.swapLanguages}
          >
            {swapped ? <ArrowLeftRight size={13} aria-hidden="true" /> : <ArrowRight size={13} aria-hidden="true" />}
          </button>
          <LanguageMenu
            buttonClassName="translation-panel__lang"
            ariaLabel={text.targetLanguage}
            value={target}
            options={targetOptions}
            disabled={isLoading}
            onChange={(next) => setDirection(changeTargetLanguage(settings.direction, next))}
          />
        </div>
        {settings.direction === "auto" && <span className="translation-panel__hint">{text.autoHint}</span>}
        <button type="button" className={`translation-panel__provider${hasSecret ? "" : " translation-panel__provider--no-key"}`} onClick={onOpenSettings} title={text.serviceSettings}>
          <span className="translation-panel__dot" aria-hidden="true" />
          <span className="translation-panel__provider-name">{model ? `${providerName} · ${model}` : providerName}</span>
        </button>
      </div>
      <div className="translation-panel__panes">
        <div className="translation-panel__pane translation-panel__pane--source" onMouseDown={focusSource}>
          <div className="translation-panel__head">
            <span className="translation-panel__label">{text.source}</span>
            {hasContent && (
              <button
                type="button"
                className="translation-panel__clear-top"
                onClick={clearSource}
                aria-label={text.clearSource}
                title={text.clearSource}
              >
                <X size={13} aria-hidden="true" />
              </button>
            )}
          </div>
          <textarea ref={inputRef} rows={1} aria-label={text.source} value={input} placeholder={text.panelPlaceholder} onKeyDown={handleInputKeyDown} onChange={(event) => { updatePanelDraft({ input: event.target.value, error: "", didCopy: false }); }} />
          <div className="translation-panel__foot">
            <span className="translation-panel__count">{count > 0 ? text.charCount(count) : ""}</span>
            <button type="button" className="translation-panel__icon" onClick={() => void paste()} aria-label={text.paste} title={text.paste}><Clipboard size={15} aria-hidden="true" /></button>
            <button type="button" className="translation-panel__icon" onClick={clearSource} disabled={!hasContent} aria-label={text.clearSource} title={text.clearSource}><X size={15} aria-hidden="true" /></button>
            <button type="button" className="translation-panel__primary" onClick={() => void submit()} disabled={isLoading || !input.trim()}>
              {text.translate}<kbd aria-hidden="true">Enter</kbd>
            </button>
          </div>
        </div>
        <div className="translation-panel__pane translation-panel__pane--result" aria-live="polite" aria-busy={isLoading} aria-label={text.result}>
          <span className="translation-panel__label">{text.result}</span>
          {isLoading ? (
            <div className="translation-panel__skeleton" aria-label={text.loading}><i /><i /><i /></div>
          ) : error ? (
            <div className="translation-panel__state translation-panel__state--error" role="alert">
              <strong>{error}</strong>
              <div className="translation-panel__state-actions">
                {input.trim() && <button type="button" className="translation-panel__ghost" onClick={() => void submit()}>{text.retry}</button>}
                <button type="button" className="translation-panel__ghost" onClick={onOpenSettings}>{text.openSettings}</button>
              </div>
            </div>
          ) : !hasSecret && !output ? (
            <div className="translation-panel__state">
              <strong>{text.noSecretTitle(providerName)}</strong>
              <span>{isMacOS ? text.noSecretBodyMac : text.noSecretBody}</span>
              <div className="translation-panel__state-actions">
                <button type="button" className="translation-panel__ghost" onClick={onOpenSettings}>{text.openSettings}</button>
              </div>
            </div>
          ) : (
            <>
              <div className="translation-panel__output">{output || <span className="translation-panel__empty">{text.emptyResult}</span>}</div>
              <div className="translation-panel__foot">
                {didCopy && <span className="translation-panel__copied">{text.copied}</span>}
                <button type="button" className="translation-panel__icon" onClick={() => void copyResult()} disabled={!output} aria-label={didCopy ? text.copied : text.copy} title={text.copy}>{didCopy ? <Check size={15} aria-hidden="true" /> : <Copy size={15} aria-hidden="true" />}</button>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
