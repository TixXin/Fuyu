import { useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { Keyboard, X } from "lucide-react";
import type { ActionEntry, CommandItem } from "@fuyu/plugin-services";
import { useErrorText, useTranslation } from "../../../i18n";
import { buildShortcutFromEvent, shortcutLabel } from "../../../lib/shortcut/shortcut";
import { useShortcutCapture } from "../../../lib/shortcut/useShortcutCapture";
import { OWNER } from "../plugin/owner.ts";
import { isLocalId } from "./draft.ts";
import { actionsClient, commandsClient } from "./useActionList.ts";

export function ActionShortcut({ entry, command }: { entry: ActionEntry; command: CommandItem | null }) {
  const t = useTranslation().settings.actions;
  const errorText = useErrorText();
  const [recording, setRecording] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const canSet = command !== null || isLocalId(entry.id);
  const keybinding = command?.keybinding ?? null;
  const title = typeof entry.doc.title === "string" ? entry.doc.title : entry.id;

  const save = (next: string) => {
    setRecording(false);
    setError(null);
    const done = command
      ? commandsClient.setKeybinding({ plugin: OWNER, command: command.id, keybinding: next })
      : actionsClient.save({ doc: next ? { ...entry.doc, keybinding: next } : entry.doc });
    void done.catch((failure: unknown) => setError(errorText(failure)));
  };

  useShortcutCapture(recording, save);

  const onKeyDown = (event: ReactKeyboardEvent<HTMLButtonElement>) => {
    if (!recording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      setRecording(false);
      return;
    }
    const next = buildShortcutFromEvent(event.nativeEvent);
    if (next) save(next);
  };

  const conflict = Boolean(keybinding) && (command?.conflicts.length ?? 0) > 0;
  return (
    <span className="actions-shortcut">
      <button
        className={`actions-btn actions-btn--sm${recording ? " actions-btn--recording" : ""}${conflict ? " actions-btn--warn" : ""}`}
        type="button"
        data-action="shortcut"
        disabled={!canSet}
        title={canSet ? `${t.shortcut}: ${title}` : t.shortcutNeedsSurface}
        aria-label={`${t.shortcut}: ${title}`}
        onClick={(event) => {
          event.currentTarget.focus();
          setRecording(true);
        }}
        onKeyDown={onKeyDown}
        onBlur={() => setRecording(false)}
      >
        <Keyboard size={13} strokeWidth={2.1} aria-hidden="true" />
        {recording ? t.shortcutPress : keybinding ? <kbd className="actions-kbd">{shortcutLabel(keybinding)}</kbd> : t.shortcutNone}
      </button>
      {keybinding && command ? (
        <button className="actions-icon-btn" type="button" aria-label={t.shortcutClear} title={t.shortcutClear} onClick={() => save("")}>
          <X size={13} strokeWidth={2.3} aria-hidden="true" />
        </button>
      ) : null}
      {error ? (
        <span className="actions-row__error" role="alert">
          {error}
        </span>
      ) : null}
    </span>
  );
}
