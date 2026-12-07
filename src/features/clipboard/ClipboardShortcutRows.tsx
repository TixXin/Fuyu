import { useEffect, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { ShortcutKeys } from "../../components/controls/ShortcutKeys";
import { ShortcutProblemLine } from "../../components/controls/ShortcutProblemLine";
import { useTranslation } from "../../i18n";
import { ShortcutResetButton } from "../../components/controls/ShortcutResetButton";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { getClipboardShortcutError, listenClipboardShortcutStatus, type ClipboardHistorySettings } from "./api";
import { isMacOS } from "../../lib/platform";
import { buildShortcutFromEvent, shortcutLabel } from "../../lib/shortcut/shortcut";
import { DEFAULT_CLIPBOARD_SHORTCUT, normalizeClipboardShortcut } from "./shortcut";
import { useShortcutCapture } from "../../lib/shortcut/useShortcutCapture";
import "../../components/controls/ShortcutControl.css";

export function ClipboardShortcutRows({ clipboardSettings, onClipboardSettingsChange, takenBy }: {
  clipboardSettings: ClipboardHistorySettings;
  onClipboardSettingsChange: (settings: ClipboardHistorySettings) => void;
  takenBy: (shortcut: string) => string | null;
}) {
  const t = useTranslation();
  const [isRecording, setIsRecording] = useState(false);
  const [registerError, setRegisterError] = useState("");
  const [conflict, setConflict] = useState("");
  const shortcut = normalizeClipboardShortcut(clipboardSettings.shortcut);

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void getClipboardShortcutError()
      .then((error) => { if (!didCancel) setRegisterError(error ?? ""); })
      .catch(() => {});
    void listenClipboardShortcutStatus((error) => setRegisterError(error ?? ""))
      .then((nextUnlisten) => { if (didCancel) nextUnlisten(); else unlisten = nextUnlisten; })
      .catch((error: unknown) => console.error("Failed to listen for clipboard shortcut status", error));
    return () => { didCancel = true; unlisten?.(); };
  }, []);

  useShortcutCapture(isRecording, (shortcut) => {
    setIsRecording(false);
    apply(shortcut);
  });

  const record = (event: ReactKeyboardEvent<HTMLButtonElement>) => {
    if (!isRecording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") { setIsRecording(false); return; }
    const next = buildShortcutFromEvent(event.nativeEvent);
    if (!next) return;
    setIsRecording(false);
    apply(next);
  };

  const apply = (next: string) => {
    const owner = takenBy(next);
    setConflict(owner ? t.settings.shortcuts.taken(shortcutLabel(next), owner) : "");
    if (!owner) onClipboardSettingsChange({ ...clipboardSettings, shortcut: next });
  };

  const duplicate = clipboardSettings.shortcutEnabled && shortcut ? takenBy(shortcut) : null;
  const invalid = registerError === "invalid" ? (isMacOS ? t.settings.shortcuts.shortcutInvalidMac : t.settings.shortcuts.shortcutInvalid) : null;
  const problem = !clipboardSettings.shortcutEnabled
    ? {}
    : conflict
      ? { message: conflict }
      : duplicate
        ? { message: t.settings.shortcuts.duplicate(shortcutLabel(shortcut), duplicate) }
        : invalid
          ? { message: invalid }
          : registerError
            ? { taken: shortcut }
            : {};

  const winV = !isMacOS && clipboardSettings.winV;
  const neither = !clipboardSettings.shortcutEnabled && !winV;

  return (
    <>
      {!isMacOS && (
        <SettingsToggleRow
          title={t.settings.clipboard.winV}
          description={t.settings.clipboard.winVHint}
          checked={clipboardSettings.winV}
          onChange={(winV) => onClipboardSettingsChange({ ...clipboardSettings, winV })}
        />
      )}
      <SettingsToggleRow
        title={winV ? t.settings.clipboard.backupShortcut : t.settings.clipboard.shortcutEnabled}
        description={winV ? t.settings.clipboard.backupShortcutHint : undefined}
        checked={clipboardSettings.shortcutEnabled}
        onChange={(shortcutEnabled) => onClipboardSettingsChange({ ...clipboardSettings, shortcutEnabled })}
      />
      <div className="shortcut-row">
        <div className={`shortcut-control${clipboardSettings.shortcutEnabled ? "" : " shortcut-control--disabled"}`}>
          <div className="shortcut-control__meta">
            <span>{t.settings.clipboard.shortcut}</span>
            <strong>{shortcutLabel(shortcut)}</strong>
          </div>
          <div className="shortcut-control__actions">
            <ShortcutResetButton
              label={t.settings.shortcuts.reset(shortcutLabel(DEFAULT_CLIPBOARD_SHORTCUT))}
              isDefault={shortcut === DEFAULT_CLIPBOARD_SHORTCUT}
              disabled={!clipboardSettings.shortcutEnabled}
              onReset={() => apply(DEFAULT_CLIPBOARD_SHORTCUT)}
            />
            <button
              className={`shortcut-record-button${isRecording ? " shortcut-record-button--recording" : ""}`}
              type="button"
              disabled={!clipboardSettings.shortcutEnabled}
              onClick={(event) => { event.currentTarget.focus(); setIsRecording(true); }}
              onKeyDown={record}
              onBlur={() => setIsRecording(false)}
            >
              <ShortcutKeys prompt={isRecording ? t.settings.clipboard.pressKeys : null} label={shortcutLabel(shortcut)} />
            </button>
          </div>
        </div>
        <ShortcutProblemLine {...problem} />
        {neither && <p className="shortcut-control__note" role="status">{t.settings.clipboard.noShortcut}</p>}
      </div>
    </>
  );
}
