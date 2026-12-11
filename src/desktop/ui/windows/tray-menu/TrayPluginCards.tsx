import { useTranslation } from "../../i18n";
import { cardCommandId, type TrayCardTone, type TrayPluginCard } from "./pluginCards";
import type { TrayCardProps } from "./types";
import "./TrayPluginCards.css";

type Props = Pick<TrayCardProps, "data" | "handlers">;

function CardBody({ item, run }: { item: TrayPluginCard; run: (command: string) => void }) {
  const { card } = item;
  if (card.kind === "status") {
    return (
      <div className="tray-pcard__status">
        <b className={`tray-pcard__value tray-pcard__value--${(card.tone ?? "neutral") satisfies TrayCardTone}`}>{card.value}</b>
        {card.caption ? <span className="tray-pcard__caption">{card.caption}</span> : null}
      </div>
    );
  }
  if (card.kind === "list") {
    return (
      <ul className="tray-pcard__list">
        {card.items.map((entry) => (
          <li key={entry.id} className="tray-pcard__row">
            <span className="tray-pcard__text">
              <span className="tray-pcard__title" title={entry.title}>{entry.title}</span>
              {entry.caption ? <span className="tray-pcard__caption" title={entry.caption}>{entry.caption}</span> : null}
            </span>
            {entry.action ? (
              <button type="button" className="tray-pcard__button" data-plugin-card-command={cardCommandId(item.plugin, entry.action.command)} onClick={() => run(entry.action!.command)}>
                {entry.action.label}
              </button>
            ) : null}
          </li>
        ))}
      </ul>
    );
  }
  return (
    <div className="tray-pcard__buttons">
      {card.controls.map((control) => (
        <button key={control.id} type="button" className="tray-pcard__button" data-plugin-card-command={cardCommandId(item.plugin, control.command)} onClick={() => run(control.command)}>
          {control.label}
        </button>
      ))}
    </div>
  );
}

export function TrayPluginCards({ data, handlers }: Props) {
  const text = useTranslation().trayMenu;
  if (data.cards.length === 0) return null;
  return (
    <div className="tray-pcards" role="group" aria-label={text.pluginCards}>
      {data.cards.map((item) => (
        <section key={item.plugin} className="tray-pcard" aria-label={item.card.title ?? item.name} data-plugin-card={item.plugin}>
          <header className="tray-pcard__head">
            <span className="tray-pcard__name" title={item.name}>{item.card.title ?? item.name}</span>
            {item.card.title ? <span className="tray-pcard__from" title={item.name}>{item.name}</span> : null}
          </header>
          <CardBody item={item} run={(command) => handlers.onAction("command", cardCommandId(item.plugin, command))} />
        </section>
      ))}
    </div>
  );
}
