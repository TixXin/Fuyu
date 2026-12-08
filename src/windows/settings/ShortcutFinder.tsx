import { useState, type KeyboardEvent } from "react";
import { ShortcutKeys } from "../../components/controls/ShortcutKeys";
import { buildShortcutFromEvent, shortcutLabel } from "../../lib/shortcut/shortcut";
import { useShortcutCapture } from "../../lib/shortcut/useShortcutCapture";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import type { SettingsCategory } from "./categories";
import { findShortcutOwners, type ShortcutOwner } from "../../lib/shortcut/conflicts";

export function ShortcutFinder({ owners, onOpenPage }: {
  owners: readonly ShortcutOwner[];
  onOpenPage: (page: SettingsCategory) => void;
}) {
  const t = useTranslation();
  const text = t.settings.shortcuts;
  const [recording, setRecording] = useState(false);
  const [pressed, setPressed] = useState<string | null>(null);
  const matches = pressed
    ? findShortcutOwners(pressed, owners).filter((candidate, index, list) => list.findIndex((item) => item.id === candidate.id) === index)
    : [];
  const owner = matches[0];

  useShortcutCapture(recording, (shortcut) => {
    setRecording(false);
    setPressed(shortcut);
  });

  const record = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (!recording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") { setRecording(false); return; }
    const shortcut = buildShortcutFromEvent(event.nativeEvent);
    if (!shortcut) return;
    setRecording(false);
    setPressed(shortcut);
  };

  const home = owner?.home as SettingsCategory | undefined;
  const conflictHomes = [...new Set(matches.map((match) => match.home).filter((page): page is SettingsCategory => Boolean(page)))];
  const result = !pressed ? null : matches.length > 1 ? (
    <span className="shortcut-finder__result shortcut-control__error" role="alert">
      {text.finderConflict(shortcutLabel(pressed), matches.map((match) => match.label).join(text.conflictSeparator))}
      {conflictHomes.map((page) => (
        <SettingsLinkButton key={page} onClick={() => onOpenPage(page)}>{t.settings.categories[page]}</SettingsLinkButton>
      ))}
    </span>
  ) : owner ? (
    <span className="shortcut-finder__result" role="status">
      {text.finderUsed(shortcutLabel(pressed), owner.label, home ? t.settings.categories[home] : text.featureTitle)}
      {home ? <SettingsLinkButton onClick={() => onOpenPage(home)}>{text.finderOpen}</SettingsLinkButton> : null}
    </span>
  ) : (
    <span className="shortcut-finder__result shortcut-finder__result--free" role="status">{text.finderFree(shortcutLabel(pressed))}</span>
  );

  return (
    <SettingsGroup footer={result}>
      <SettingsRow
        title={text.finderTitle}
        description={text.finderDescription}
        control={
          <button
            className={`shortcut-record-button${recording ? " shortcut-record-button--recording" : ""}`}
            type="button"
            aria-label={text.finderTitle}
            onClick={(event) => { event.currentTarget.focus(); setRecording(true); }}
            onKeyDown={record}
            onBlur={() => setRecording(false)}
          >
            <ShortcutKeys prompt={recording ? text.finderPress : pressed ? null : text.finderIdle} label={shortcutLabel(pressed ?? "")} />
          </button>
        }
      />
    </SettingsGroup>
  );
}
