import { resolveViewText, type ViewAction, type ViewDocument } from "@fuyu/plugin-view";
import { useLocale, useTranslation } from "../../i18n";
import { cardActionTarget, cardCommandId, isTrayViewDocument, trayCardTone, trayCardView, type TrayPluginCard } from "./pluginCards";
import type { TrayCardProps } from "./types";
import "./TrayPluginCards.css";

type Props = Pick<TrayCardProps, "data" | "handlers">;

function triggerAction(item: TrayPluginCard, action: ViewAction, handlers: Props["handlers"]) {
  if (isTrayViewDocument(item.view)) {
    handlers.onAction("card_action", cardActionTarget(item.plugin, action.id));
    return;
  }
  if (action.dispatch.kind === "command") {
    handlers.onAction("command", cardCommandId(item.plugin, action.dispatch.command));
  }
}

function commandAttr(item: TrayPluginCard, action: ViewAction): string | undefined {
  return action.dispatch.kind === "command" ? cardCommandId(item.plugin, action.dispatch.command) : undefined;
}

function CardViewBody({ item, doc, locale, handlers }: { item: TrayPluginCard; doc: ViewDocument; locale: string; handlers: Props["handlers"] }) {
  const { block } = doc;
  if (block.type === "metric") {
    const value = resolveViewText(block.value, locale);
    const caption = resolveViewText(block.caption, locale);
    const tone = trayCardTone(block.tone ?? (item.card.kind === "status" ? item.card.tone : undefined));
    const action = block.actions?.[0];
    return (
      <div className="tray-pcard__status">
        <b className={`tray-pcard__value tray-pcard__value--${tone}`}>{value}</b>
        {caption ? <span className="tray-pcard__caption">{caption}</span> : null}
        {typeof block.progress === "number" && Number.isFinite(block.progress) ? (
          <div className="tray-pcard__progress" role="progressbar" aria-valuenow={Math.round(block.progress * 100)} aria-valuemin={0} aria-valuemax={100}>
            <span className="tray-pcard__progress-fill" style={{ width: `${Math.max(0, Math.min(100, block.progress * 100))}%` }} />
          </div>
        ) : null}
        {action ? (
          <div className="tray-pcard__buttons">
            <button
              type="button"
              className="tray-pcard__button"
              data-plugin-card-command={commandAttr(item, action)}
              onClick={() => triggerAction(item, action, handlers)}
            >
              {resolveViewText(action.title, locale, action.id)}
            </button>
          </div>
        ) : null}
      </div>
    );
  }
  if (block.type === "list") {
    const items = block.items ?? block.sections?.flatMap((section) => section.items) ?? [];
    return (
      <ul className="tray-pcard__list">
        {items.map((entry) => {
          const title = resolveViewText(entry.title, locale);
          const subtitle = resolveViewText(entry.subtitle, locale);
          const action = entry.actions?.[0];
          return (
            <li key={entry.id} className="tray-pcard__row">
              <span className="tray-pcard__text">
                <span className="tray-pcard__title" title={title}>{title}</span>
                {subtitle ? <span className="tray-pcard__caption" title={subtitle}>{subtitle}</span> : null}
              </span>
              {action ? (
                <button
                  type="button"
                  className="tray-pcard__button"
                  data-plugin-card-command={commandAttr(item, action)}
                  onClick={() => triggerAction(item, action, handlers)}
                >
                  {resolveViewText(action.title, locale, action.id)}
                </button>
              ) : null}
            </li>
          );
        })}
      </ul>
    );
  }
  if (block.type === "controls") {
    return (
      <div className="tray-pcard__buttons">
        {block.items
          .filter((control) => control.kind === "button")
          .map((control) => (
            <button
              key={control.id}
              type="button"
              className="tray-pcard__button"
              data-plugin-card-command={commandAttr(item, control.action)}
              onClick={() => triggerAction(item, control.action, handlers)}
            >
              {resolveViewText(control.label, locale, control.id)}
            </button>
          ))}
      </div>
    );
  }
  return null;
}

export function TrayPluginCards({ data, handlers }: Props) {
  const text = useTranslation().trayMenu;
  const { locale } = useLocale();
  if (data.cards.length === 0) return null;
  return (
    <div className="tray-pcards" role="group" aria-label={text.pluginCards}>
      {data.cards.map((item) => {
        const doc = trayCardView(item, locale);
        const cardTitle = resolveViewText(doc.title, locale) || item.card.title || null;
        return (
          <section key={item.plugin} className="tray-pcard" aria-label={cardTitle ?? item.name} data-plugin-card={item.plugin}>
            <header className="tray-pcard__head">
              <span className="tray-pcard__name" title={item.name}>{cardTitle ?? item.name}</span>
              {cardTitle ? <span className="tray-pcard__from" title={item.name}>{item.name}</span> : null}
            </header>
            <CardViewBody item={item} doc={doc} locale={locale} handlers={handlers} />
          </section>
        );
      })}
    </div>
  );
}
