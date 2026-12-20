import { ArrowUpRight, BellOff, Check, Lightbulb, Plug } from "lucide-react";
import { useTranslation } from "../../../i18n";
import type { HintAction } from "./hints";
import type { FirstHintsController } from "./useFirstHints";
import "./FirstHintNotice.css";

export function FirstHintNotice({ hints }: { hints: FirstHintsController }) {
  const t = useTranslation().island.firstHint;
  if (!hints.current) return null;
  return (
    <span className="first-hint" role="status" data-first-hint={hints.current.id} data-hover-zone="actions" onPointerEnter={hints.hold} onPointerLeave={hints.release}>
      <Lightbulb className="first-hint__icon" size={14} strokeWidth={2} aria-hidden="true" />
      <span className="first-hint__text">{t.tips[hints.current.id]}</span>
    </span>
  );
}

export function FirstHintActions({ hints, onAction }: { hints: FirstHintsController; onAction: (action: HintAction) => void }) {
  const t = useTranslation().island.firstHint;
  const current = hints.current;
  if (!current) return null;
  const stop = (run: () => void) => (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    run();
  };
  const action = current.action;
  const actionLabel = action?.kind === "connectTools" ? t.connectTools : t.openSettings;
  return (
    <span className="first-hint__actions" data-hover-zone="actions" onPointerEnter={hints.hold} onPointerLeave={hints.release}>
      {action ? (
        <button
          className="first-hint__action"
          type="button"
          data-hint-action={action.kind}
          aria-label={actionLabel}
          title={actionLabel}
          onClick={stop(() => {
            hints.dismiss();
            onAction(action);
          })}
        >
          {action.kind === "connectTools" ? <Plug size={13} strokeWidth={2} aria-hidden="true" /> : <ArrowUpRight size={13} strokeWidth={2} aria-hidden="true" />}
        </button>
      ) : null}
      <button className="first-hint__action" type="button" data-hint-action="turn-off" aria-label={t.turnOff} title={t.turnOff} onClick={stop(hints.turnOff)}>
        <BellOff size={13} strokeWidth={2} aria-hidden="true" />
      </button>
      <button className="first-hint__action" type="button" data-hint-action="got-it" aria-label={t.gotIt} title={t.gotIt} onClick={stop(hints.dismiss)}>
        <Check size={13} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}
