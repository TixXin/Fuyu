import type { Ref } from "react";
import { ArrowDownUp, Palette, Play, Scaling, Settings } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { IslandMenuRow } from "./api";
import { handleCardKeys, markCardPointer } from "./cardKeys";
import { TraySwitch } from "./TraySwitch";
import "./TrayMenuCard.css";
import "./TrayCardParts.css";
import "./IslandMenuCard.css";

export type IslandMenuHandlers = {
  onToggle: (id: string) => void;
  onCommand: (id: string) => void;
  onArrange: () => void;
  onResize: () => void;
  onTheme: () => void;
  onSettings: () => void;
  onClose: () => void;
};

export function IslandMenuCard({
  rows,
  light,
  mac,
  handlers,
  ref,
}: {
  rows: IslandMenuRow[];
  light: boolean;
  mac: boolean;
  handlers: IslandMenuHandlers;
  ref?: Ref<HTMLDivElement>;
}) {
  const t = useTranslation();
  const text = t.trayMenu;
  const commands = rows.filter((row) => row.command);
  const items = rows.filter((row) => !row.command);
  return (
    <div
      ref={ref}
      className={`tray-card tray-card--island${light ? " tray-card--light" : ""}${mac ? " tray-card--mac" : ""}`}
      role="dialog"
      aria-label={text.islandMenu}
      onPointerDown={markCardPointer}
      onKeyDown={(event) => handleCardKeys(event, handlers.onClose)}
    >
      {items.length > 0 ? (
        <div className="tray-card__island-items" role="group" aria-label={text.islandMenuItems}>
          <span className="tray-card__island-title" aria-hidden="true">{text.islandMenuItems}</span>
          {items.map((row) => (
            <TraySwitch key={row.id} className="tray-card__island-row" label={row.name} checked={row.shown} onToggle={() => handlers.onToggle(row.id)} />
          ))}
        </div>
      ) : null}
      <div className={items.length > 0 ? "tray-card__menu" : "tray-card__menu tray-card__menu--alone"}>
        {commands.map((row) => (
          <button key={row.id} type="button" className="tray-card__menu-row" data-plugin-command={row.id} title={row.name} onClick={() => handlers.onCommand(row.id)}>
            <Play size={14} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
            <span>{row.name}</span>
          </button>
        ))}
        <button type="button" className="tray-card__menu-row" onClick={handlers.onArrange}>
          <ArrowDownUp size={14} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
          <span>{t.island.arrangeItems}</span>
        </button>
        <button type="button" className="tray-card__menu-row" onClick={handlers.onResize}>
          <Scaling size={14} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
          <span>{t.island.resize.menu}</span>
        </button>
        <button type="button" className="tray-card__menu-row" onClick={handlers.onTheme}>
          <Palette size={14} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
          <span>{t.island.changeTheme}</span>
        </button>
        <button type="button" className="tray-card__menu-row" onClick={handlers.onSettings}>
          <Settings size={14} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
          <span>{t.island.openSettings}</span>
        </button>
      </div>
    </div>
  );
}
