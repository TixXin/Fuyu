import { useState, type KeyboardEvent } from "react";
import { X } from "lucide-react";
import { ShortcutKeys } from "../../components/controls/ShortcutKeys";
import { ShortcutProblemLine } from "../../components/controls/ShortcutProblemLine";
import { ShortcutResetButton } from "../../components/controls/ShortcutResetButton";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { buildShortcutFromEvent, shortcutLabel } from "../../lib/shortcut/shortcut";
import { useShortcutCapture } from "../../lib/shortcut/useShortcutCapture";
import { DEFAULT_SHORTCUTS, SHORTCUT_ACTIONS, type ScreenshotSettings, type ShortcutAction } from "./settings";
import { useShortcutStatus } from "./useShortcutStatus";
import "../../components/controls/ShortcutControl.css";
import "./ScreenshotShortcutRows.css";

export function ScreenshotShortcutRows({ settings, onSettingsChange, takenBy }: {
  settings: ScreenshotSettings;
  onSettingsChange: (settings: ScreenshotSettings) => void;
  takenBy: (shortcut: string, action: ShortcutAction) => string | null;
}) {
  const t = useTranslation();
  const text = t.settings.screenshot;
  const status = useShortcutStatus();
  const [recording, setRecording] = useState<ShortcutAction | null>(null);
  const [conflict, setConflict] = useState<{ action: ShortcutAction; message: string } | null>(null);

  const apply = (action: ShortcutAction, shortcut: string) => {
    const owner = shortcut ? takenBy(shortcut, action) : null;
    if (owner) {
      setConflict({ action, message: t.settings.shortcuts.taken(shortcutLabel(shortcut), owner) });
      return;
    }
    setConflict(null);
    onSettingsChange({ ...settings, shortcuts: { ...settings.shortcuts, [action]: shortcut } });
  };

  useShortcutCapture(recording !== null, (shortcut) => {
    if (!recording) return;
    setRecording(null);
    apply(recording, shortcut);
  });

  const record = (event: KeyboardEvent<HTMLButtonElement>) => {
    const action = recording;
    if (!action) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") { setRecording(null); return; }
    const shortcut = buildShortcutFromEvent(event.nativeEvent);
    if (!shortcut) return;
    setRecording(null);
    apply(action, shortcut);
  };

  const problemOf = (action: ShortcutAction, value: string) => {
    if (conflict?.action === action) return { message: conflict.message };
    const duplicate = value ? takenBy(value, action) : null;
    if (duplicate) return { message: t.settings.shortcuts.duplicate(shortcutLabel(value), duplicate) };
    const found = status.find((entry) => entry.action === action);
    if (!found) return {};
    if (found.problem === "taken") return { taken: value };
    return { message: isMacOS && found.problem === "invalid" ? text.shortcutInvalidMac : text.shortcutProblem[found.problem] };
  };

  const macHints: Partial<Record<ShortcutAction, string>> = { region: text.regionHintMac, text: text.textHintMac, record: text.recordHintMac };

  return SHORTCUT_ACTIONS.map((action) => {
    const value = settings.shortcuts[action];
    const fallback = DEFAULT_SHORTCUTS[action];
    const problem = problemOf(action, value);
    return (
      <div className="shortcut-row" key={action}>
        <div className="shortcut-control">
          <div className="shortcut-control__meta">
            <span className="screenshot-shortcut-title">
              {text.actions[action]}
              <SettingsInfoHint content={(isMacOS && macHints[action]) || text.actionHints[action]} />
            </span>
            <strong>{value ? shortcutLabel(value) : text.shortcutOff}</strong>
          </div>
          <div className="shortcut-control__actions">
            {fallback && <ShortcutResetButton label={t.settings.shortcuts.reset(shortcutLabel(fallback))} isDefault={value === fallback} onReset={() => apply(action, fallback)} />}
            {value && (
              <button className="shortcut-reset-button" type="button" aria-label={text.turnOffShortcut(text.actions[action])} onClick={() => apply(action, "")}>
                <X size={14} strokeWidth={2.3} aria-hidden="true" />
              </button>
            )}
            <button
              className={`shortcut-record-button${recording === action ? " shortcut-record-button--recording" : ""}`}
              type="button"
              onClick={(event) => { event.currentTarget.focus(); setRecording(action); }}
              onKeyDown={record}
              onBlur={() => setRecording((current) => (current === action ? null : current))}
            >
              <ShortcutKeys prompt={recording === action ? t.translator.pressShortcut : value ? null : text.setShortcut} label={shortcutLabel(value)} />
            </button>
          </div>
        </div>
        <ShortcutProblemLine {...problem} />
      </div>
    );
  });
}
