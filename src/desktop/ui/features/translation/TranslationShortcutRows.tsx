import { useEffect, useState, type Dispatch, type KeyboardEvent, type SetStateAction } from "react";
import { X } from "lucide-react";
import { ShortcutKeys } from "../../components/controls/ShortcutKeys";
import { ShortcutProblemLine } from "../../components/controls/ShortcutProblemLine";
import { ShortcutResetButton } from "../../components/controls/ShortcutResetButton";
import { useErrorText, useTranslation } from "../../i18n";
import { isNativeError } from "../../i18n/nativeError";
import { buildShortcutFromEvent, shortcutLabel } from "../../lib/shortcut/shortcut";
import { useShortcutCapture } from "../../lib/shortcut/useShortcutCapture";
import { setTranslationSelectionShortcut, setTranslationShortcut } from "./api";
import { DEFAULT_SETTINGS, type TranslationSettings } from "../../lib/ai-services/storage";
import "../../components/controls/ShortcutControl.css";

export type TranslationShortcutTarget = "window" | "selection";

type RowProblem = { message?: string; taken?: string };

export function TranslationShortcutRows({ settings, onSettingsChange, takenBy }: {
  settings: TranslationSettings;
  onSettingsChange: Dispatch<SetStateAction<TranslationSettings>>;
  takenBy: (shortcut: string, target: TranslationShortcutTarget) => string | null;
}) {
  const t = useTranslation();
  const errorText = useErrorText();
  const [recording, setRecording] = useState<TranslationShortcutTarget | null>(null);
  const [problems, setProblems] = useState<Record<TranslationShortcutTarget, RowProblem>>({ window: {}, selection: {} });
  const setProblem = (target: TranslationShortcutTarget, problem: RowProblem) => setProblems((current) => ({ ...current, [target]: problem }));
  const failed = (target: TranslationShortcutTarget, shortcut: string, failure: unknown) =>
    setProblem(target, isNativeError(failure) && failure.code === "shortcut.taken" ? { taken: shortcut } : { message: errorText(failure) });

  useEffect(() => {
    let didCancel = false;
    const check = (target: TranslationShortcutTarget, shortcut: string, register: Promise<string>) => {
      void register
        .then(() => { if (!didCancel) setProblem(target, {}); })
        .catch((failure) => { if (!didCancel) failed(target, shortcut, failure); });
    };
    check("window", settings.shortcut, setTranslationShortcut(settings.shortcut));
    check("selection", settings.selectionShortcut, setTranslationSelectionShortcut(settings.selectionShortcut));
    return () => { didCancel = true; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useShortcutCapture(recording !== null, (shortcut) => {
    if (!recording) return;
    setRecording(null);
    apply(recording, shortcut);
  });

  const record = (event: KeyboardEvent<HTMLButtonElement>) => {
    const target = recording;
    if (!target) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") { setRecording(null); return; }
    const shortcut = buildShortcutFromEvent(event.nativeEvent);
    if (!shortcut) return;
    setRecording(null);
    apply(target, shortcut);
  };

  const apply = (target: TranslationShortcutTarget, shortcut: string) => {
    const owner = shortcut ? takenBy(shortcut, target) : null;
    if (owner) { setProblem(target, { message: t.settings.shortcuts.taken(shortcutLabel(shortcut), owner) }); return; }
    const register = target === "window" ? setTranslationShortcut : setTranslationSelectionShortcut;
    void register(shortcut)
      .then((registered) => {
        onSettingsChange((current) => target === "window"
          ? { ...current, shortcut: registered }
          : { ...current, selectionShortcut: registered });
        setProblem(target, {});
      })
      .catch((failure) => failed(target, shortcut, failure));
  };

  const rows: [TranslationShortcutTarget, string, string, string][] = [
    ["window", t.settings.shortcuts.openTranslation, settings.shortcut, DEFAULT_SETTINGS.shortcut],
    ["selection", t.settings.translation.selectionShortcut, settings.selectionShortcut, DEFAULT_SETTINGS.selectionShortcut],
  ];

  const problemOf = (target: TranslationShortcutTarget, value: string): RowProblem => {
    const current = problems[target];
    if (current.message || current.taken) return current;
    const owner = value ? takenBy(value, target) : null;
    return owner ? { message: t.settings.shortcuts.duplicate(shortcutLabel(value), owner) } : {};
  };

  return rows.map(([target, label, value, fallback]) => (
    <div className="shortcut-row" key={target}>
      <div className="shortcut-control">
        <div className="shortcut-control__meta">
          <span>{label}</span>
          <strong>{value ? shortcutLabel(value) : t.settings.translation.shortcutOff}</strong>
        </div>
        <div className="shortcut-control__actions">
          <ShortcutResetButton label={t.settings.shortcuts.reset(shortcutLabel(fallback))} isDefault={value === fallback} onReset={() => apply(target, fallback)} />
          {value && (
            <button className="shortcut-reset-button" type="button" aria-label={t.settings.translation.turnOffShortcut(label)} onClick={() => apply(target, "")}>
              <X size={14} strokeWidth={2.3} aria-hidden="true" />
            </button>
          )}
          <button
            className={`shortcut-record-button${recording === target ? " shortcut-record-button--recording" : ""}`}
            type="button"
            onClick={(event) => { event.currentTarget.focus(); setRecording(target); }}
            onKeyDown={record}
            onBlur={() => setRecording((current) => (current === target ? null : current))}
          >
            <ShortcutKeys prompt={recording === target ? t.translator.pressShortcut : value ? null : t.settings.translation.setShortcut} label={shortcutLabel(value)} />
          </button>
        </div>
      </div>
      <ShortcutProblemLine {...problemOf(target, value)} />
    </div>
  ));
}
