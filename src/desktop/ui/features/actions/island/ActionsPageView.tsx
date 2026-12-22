import { LayoutGrid, PanelRight, Play, Square, Zap } from "lucide-react";
import type { ActionEntry } from "@fuyu/plugin-services";
import { CustomPageIcon } from "../../../components/page-icons/CustomPageIcon";
import { useLocale, useTranslation } from "../../../i18n";
import { ActionConfirm } from "./ActionConfirm";
import { ActionParamsForm } from "./ActionParamsForm";
import { ActionResultCard, type SettingsTarget } from "./ActionResultCard";
import { ActionSecretsForm } from "./ActionSecretsForm";
import { DOCK_MAX, iconOf, langOf, titleOf, type IslandPicks } from "./runModel.ts";
import type { ActionsIsland } from "./useActionRuns.ts";
import "../../../components/list/IslandList.css";
import "./ActionsIsland.css";

export type ActionsPageViewProps = {
  island: Pick<ActionsIsland, "prompt" | "running" | "card" | "submitting" | "secretFailed" | "start" | "answerParams" | "answerSecrets" | "confirm" | "dismissPrompt" | "cancel" | "dismissCard">;
  entries: readonly ActionEntry[] | null;
  unreadable?: boolean;
  picks: IslandPicks;
  onToggle: (place: keyof IslandPicks, id: string) => void;
  onSettings: (target: SettingsTarget) => void;
};

export function ActionsPageView({ island, entries, unreadable = false, picks, onToggle, onSettings }: ActionsPageViewProps) {
  const t = useTranslation().actions;
  const lang = langOf(useLocale().locale);
  const { prompt, running } = island;
  const dockFull = picks.dock.length >= DOCK_MAX;
  return (
    <div className="island-list-page actions-page">
      {prompt?.kind === "params" && <ActionParamsForm key={`${prompt.actionId}-params`} title={prompt.title} fields={prompt.fields} submitting={island.submitting} onSubmit={island.answerParams} onCancel={island.dismissPrompt} />}
      {prompt?.kind === "secrets" && <ActionSecretsForm key={`${prompt.actionId}-secrets`} title={prompt.title} names={prompt.names} submitting={island.submitting} failed={island.secretFailed} onSubmit={island.answerSecrets} onCancel={island.dismissPrompt} />}
      {prompt?.kind === "confirm" && <ActionConfirm key={`${prompt.actionId}-confirm-${prompt.confirm.reason}`} title={prompt.title} confirm={prompt.confirm} lang={lang} onAllow={island.confirm} onCancel={island.dismissPrompt} />}
      {!prompt && running && (
        <div className="actions-page__running" role="status">
          <Zap size={14} strokeWidth={2} aria-hidden="true" />
          <span className="actions-page__running-text">{t.running(running.title)}</span>
          {running.step !== null && <span className="actions-page__step">{t.step(running.step)}</span>}
          <button type="button" className="action-prompt__button" onClick={island.cancel}>
            <Square size={11} strokeWidth={2.4} aria-hidden="true" />
            <span>{t.cancel}</span>
          </button>
        </div>
      )}
      {!prompt && island.card && <ActionResultCard key={island.card.key} card={island.card} onClose={island.dismissCard} onSettings={onSettings} />}
      <section className="actions-page__list" aria-label={t.list.title}>
        <header className="actions-page__list-head">
          <span>{t.list.title}</span>
          <span className="actions-page__count">{t.list.count(picks.dock.length, DOCK_MAX)}</span>
        </header>
        {unreadable && <p className="actions-page__empty" role="status">{t.error.codes["state-unreadable"]}</p>}
        {entries !== null && entries.length === 0 && <p className="actions-page__empty">{t.list.empty}</p>}
        {entries?.map((entry) => {
          const title = titleOf(entry.doc, lang, entry.id);
          const docked = picks.dock.includes(entry.id);
          const inWidget = picks.widget.includes(entry.id);
          const dockLabel = docked ? t.list.undock : dockFull ? t.list.dockFull(DOCK_MAX) : t.list.dock;
          return (
            <div key={entry.id} className="actions-page__row">
              <span className="actions-page__icon" aria-hidden="true">
                <CustomPageIcon value={iconOf(entry.doc) ?? ""} fallback={Zap} size={15} strokeWidth={1.8} />
              </span>
              <span className="actions-page__title" title={title}>{title}</span>
              <button type="button" className="action-card__icon-button" aria-pressed={docked} disabled={!docked && dockFull} aria-label={dockLabel} title={dockLabel} onClick={() => onToggle("dock", entry.id)}>
                <PanelRight size={14} strokeWidth={1.9} aria-hidden="true" />
              </button>
              <button type="button" className="action-card__icon-button" aria-pressed={inWidget} aria-label={inWidget ? t.list.unwidget : t.list.widget} title={inWidget ? t.list.unwidget : t.list.widget} onClick={() => onToggle("widget", entry.id)}>
                <LayoutGrid size={14} strokeWidth={1.9} aria-hidden="true" />
              </button>
              <button type="button" className="action-card__icon-button actions-page__run" aria-label={`${t.run} ${title}`} title={t.run} onClick={() => island.start(entry.id)}>
                <Play size={14} strokeWidth={1.9} aria-hidden="true" />
              </button>
            </div>
          );
        })}
      </section>
    </div>
  );
}
