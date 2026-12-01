import { Check, CircleAlert, ClipboardPaste, Copy, ListPlus, Settings2, Square, X, Zap } from "lucide-react";
import { AiSourceBadge } from "../../../components/ai-source/AiSourceBadge";
import { useTranslation, type Translations } from "../../../i18n";
import { failureText, noteLabel, type SettingsTarget } from "./ActionResultCard";
import { firstLine, type ActionCard } from "./runModel.ts";
import type { ActionRunning } from "./useActionRuns.ts";
import { useCardButtons } from "./useCardButtons.ts";
import "./ActionNotice.css";

export type ActionNoticeProps = {
  running: ActionRunning | null;
  card: ActionCard | null;
  onOpen: () => void;
  onCancel: () => void;
  onClose: () => void;
  onSettings: (target: SettingsTarget) => void;
  hold: () => void;
  release: () => void;
};

const ICONS = { copy: Copy, paste: ClipboardPaste, todo: ListPlus } as const;

export function noticeLine(running: ActionRunning | null, card: ActionCard | null, t: Translations["actions"]): string | null {
  if (card) return card.kind === "failed" ? `${t.error.title(card.title)} · ${failureText(card, t).why}` : firstLine(card.text);
  return running ? t.running(running.title) : null;
}

export function ActionNotice({ running, card, onOpen, hold, release }: ActionNoticeProps) {
  const t = useTranslation().actions;
  if (!card && running) {
    return (
      <span className="action-notice" role="status" data-state="running">
        <Zap className="action-notice__icon" size={14} strokeWidth={2} aria-hidden="true" />
        <span className="action-notice__text">{t.running(running.title)}</span>
        {running.step !== null && <span className="action-notice__step">{t.step(running.step)}</span>}
      </span>
    );
  }
  if (!card) return null;
  const failed = card.kind === "failed";
  const text = noticeLine(running, card, t);
  return (
    <span className="action-notice" role={failed ? "alert" : "status"} data-state={card.kind} onPointerEnter={hold} onPointerLeave={release}>
      {failed ? <CircleAlert className="action-notice__icon action-notice__icon--alert" size={14} strokeWidth={2} aria-hidden="true" /> : <Zap className="action-notice__icon" size={14} strokeWidth={2} aria-hidden="true" />}
      <button type="button" className="action-notice__text action-notice__open" title={t.result.open} onClick={(event) => { event.stopPropagation(); onOpen(); }}>
        {text}
      </button>
      {card.kind === "done" && card.ai && <AiSourceBadge local={card.ai.local} />}
    </span>
  );
}

export function ActionNoticeActions({ running, card, onCancel, onClose, onSettings, hold, release }: ActionNoticeProps) {
  const t = useTranslation().actions;
  const { note, press } = useCardButtons(card?.kind === "done" ? card.text : "");
  const stop = (run: () => void) => (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    run();
  };
  if (!card && running) {
    return (
      <span className="action-notice__actions">
        <button type="button" className="action-notice__action" aria-label={t.cancel} title={t.cancel} onClick={stop(onCancel)}>
          <Square size={11} strokeWidth={2.4} aria-hidden="true" />
        </button>
      </span>
    );
  }
  if (!card) return null;
  const fix = card.kind === "failed" ? failureText(card, t).fix : null;
  return (
    <span className="action-notice__actions" onPointerEnter={hold} onPointerLeave={release}>
      {card.kind === "done" && card.buttons.map((button) => {
        const Icon = note?.button !== button ? ICONS[button] : note.ok ? Check : CircleAlert;
        const label = noteLabel(button, note, t);
        return (
          <button key={button} type="button" className="action-notice__action" data-button={button} data-done={note?.button === button ? String(note.ok) : undefined} aria-label={label} title={label} onClick={stop(() => press(button))}>
            <Icon size={13} strokeWidth={2} aria-hidden="true" />
          </button>
        );
      })}
      {fix && (
        <button type="button" className="action-notice__action" aria-label={fix === "translation" ? t.error.aiSettings : t.error.plugins} title={fix === "translation" ? t.error.aiSettings : t.error.plugins} onClick={stop(() => onSettings(fix))}>
          <Settings2 size={13} strokeWidth={2} aria-hidden="true" />
        </button>
      )}
      <button type="button" className="action-notice__action" aria-label={t.close} title={t.close} onClick={stop(onClose)}>
        <X size={13} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}
