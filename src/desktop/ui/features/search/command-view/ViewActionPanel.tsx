import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { ViewAction } from "@fuyu/plugin-services";
import { useTranslation } from "../../../i18n";
import { ViewIcon } from "./ViewIcon";
import { primaryOf, shortcutLabel, textOf, type ViewLocale } from "./viewModel.ts";
import "./ViewActionPanel.css";

type Props = {
  actions: readonly ViewAction[];
  plugin: string;
  locale: ViewLocale;
  mac: boolean;
  onRun: (action: ViewAction) => void;
  onClose: () => void;
};

export function ViewActionPanel({ actions, plugin, locale, mac, onRun, onClose }: Props) {
  const t = useTranslation().search.view;
  const primary = primaryOf(actions);
  const [selected, setSelected] = useState(() => Math.max(0, primary ? actions.indexOf(primary) : 0));
  const listRef = useRef<HTMLUListElement>(null);

  useEffect(() => {
    listRef.current?.focus();
  }, []);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape" || ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k")) {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      event.stopPropagation();
      if (actions.length > 0) setSelected((selected + (event.key === "ArrowDown" ? 1 : -1) + actions.length) % actions.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      event.stopPropagation();
      const action = actions[selected];
      if (action) onRun(action);
    }
  };

  return (
    <div className="search-view__overlay" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div className="search-view__actions" role="dialog" aria-label={t.actions}>
        <div className="search-view__actions-title">{t.actions}</div>
        {actions.length === 0 ? (
          <p className="search-view__actions-empty">{t.noActions}</p>
        ) : (
          <ul
            ref={listRef}
            className="search-view__actions-list"
            role="menu"
            tabIndex={-1}
            aria-activedescendant={`search-view-action-${selected}`}
            onKeyDown={onKeyDown}
          >
            {actions.map((action, index) => (
              <li
                key={action.id}
                id={`search-view-action-${index}`}
                className={`search-view__action${index === selected ? " search-view__action--selected" : ""}${action.style === "destructive" ? " search-view__action--destructive" : ""}`}
                role="menuitem"
                onMouseMove={() => index !== selected && setSelected(index)}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => onRun(action)}
              >
                {action.icon ? <ViewIcon icon={action.icon} plugin={plugin} /> : <span className="search-view__action-spacer" aria-hidden="true" />}
                <span className="search-view__action-title">{textOf(action.title, locale)}</span>
                <kbd className="search-view__kbd">{action === primary ? (mac ? "↩" : "Enter") : shortcutLabel(action.shortcut, mac)}</kbd>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
