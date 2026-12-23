import { CircleAlert, ClipboardPaste, Copy, ListPlus, X } from "lucide-react";
import { AiSourceBadge } from "../../../components/ai-source/AiSourceBadge";
import { useTranslation, type Translations } from "../../../i18n";
import type { ActionCard, CardButton } from "./runModel.ts";
import { useCardButtons, type ButtonNote } from "./useCardButtons.ts";

export type SettingsTarget = "aiServices" | "pluginsV3";

const BUTTON_ICONS = { copy: Copy, paste: ClipboardPaste, todo: ListPlus } as const;

export function buttonLabel(button: CardButton, t: Translations["actions"]): string {
  return button === "copy" ? t.result.copy : button === "paste" ? t.result.paste : t.result.todo;
}

export type FailureText = { where: string; why: string; detail: string | null; fix: SettingsTarget | null };

export function failureText(card: Extract<ActionCard, { kind: "failed" }>, t: Translations["actions"]): FailureText {
  const where = card.step > 0 ? t.error.at(card.step, card.type) : t.error.before;
  if (card.code === "plugin-missing") return { where, why: t.error.pluginMissing(card.plugin ?? "?"), detail: null, fix: "pluginsV3" };
  const known = t.error.codes[card.code];
  if (!known) return { where, why: card.message, detail: null, fix: null };
  const detail = card.code === "http-status" || card.code === "exit" || card.code === "no-folder" ? card.message : null;
  return { where, why: known, detail, fix: card.code === "ai-not-set" ? "aiServices" : null };
}

export function noteLabel(button: CardButton, note: ButtonNote, t: Translations["actions"]): string {
  if (note?.button !== button) return buttonLabel(button, t);
  if (!note.ok) return t.result.failed;
  return button === "copy" ? t.result.copied : button === "todo" ? t.result.added : buttonLabel(button, t);
}

type ActionResultCardProps = { card: ActionCard; onClose: () => void; onSettings: (target: SettingsTarget) => void };

export function ActionResultCard({ card, onClose, onSettings }: ActionResultCardProps) {
  const t = useTranslation().actions;
  const { note, press } = useCardButtons(card.kind === "done" ? card.text : "");
  const close = (
    <button type="button" className="action-card__icon-button" aria-label={t.close} title={t.close} onClick={onClose}>
      <X size={13} strokeWidth={2} aria-hidden="true" />
    </button>
  );
  if (card.kind === "failed") {
    const failure = failureText(card, t);
    return (
      <section className="action-card" data-kind="failed" role="alert">
        <header className="action-card__head">
          <CircleAlert className="action-card__alert" size={14} strokeWidth={2} aria-hidden="true" />
          <span className="action-card__title">{t.error.title(card.title)}</span>
          {close}
        </header>
        <p className="action-card__where">{failure.where}</p>
        <p className="action-card__why">{failure.why}</p>
        {failure.detail && <p className="action-card__detail">{failure.detail}</p>}
        {failure.fix && (
          <button type="button" className="action-prompt__button action-prompt__button--primary" onClick={() => onSettings(failure.fix as SettingsTarget)}>
            {failure.fix === "aiServices" ? t.error.aiSettings : t.error.plugins}
          </button>
        )}
      </section>
    );
  }
  return (
    <section className="action-card" data-kind="done" aria-label={t.result.done(card.title)}>
      <header className="action-card__head">
        <span className="action-card__title">{card.title}</span>
        {card.ai && <AiSourceBadge local={card.ai.local} />}
        {close}
      </header>
      <p className="action-card__text">{card.text}</p>
      {card.buttons.length > 0 && (
        <div className="action-card__buttons">
          {card.buttons.map((button) => {
            const Icon = BUTTON_ICONS[button];
            const label = noteLabel(button, note, t);
            return (
              <button key={button} type="button" className="action-prompt__button" data-button={button} data-done={note?.button === button ? String(note.ok) : undefined} onClick={() => press(button)}>
                {note?.button === button && !note.ok ? <CircleAlert size={13} strokeWidth={2} aria-hidden="true" /> : <Icon size={13} strokeWidth={2} aria-hidden="true" />}
                <span>{label}</span>
              </button>
            );
          })}
        </div>
      )}
    </section>
  );
}
