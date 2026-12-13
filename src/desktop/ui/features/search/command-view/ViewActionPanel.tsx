import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Send } from "lucide-react";
import type { IntentTarget, ViewAction } from "@fuyu/plugin-services";
import { useTranslation } from "../../../i18n";
import { ViewIcon } from "./ViewIcon";
import { primaryOf, shortcutLabel, textOf, type ViewLocale } from "./viewModel.ts";
import "./ViewActionPanel.css";

type Props = {
  actions: readonly ViewAction[];
  sendToTargets?: readonly IntentTarget[];
  plugin: string;
  locale: ViewLocale;
  mac: boolean;
  onRun: (action: ViewAction) => void;
  onSendTo?: (target: IntentTarget) => void;
  onClose: () => void;
};

type MenuEntry =
  | { kind: "action"; key: string; action: ViewAction }
  | { kind: "sendTo"; key: string; target: IntentTarget };

export function ViewActionPanel({ actions, sendToTargets = [], plugin, locale, mac, onRun, onSendTo, onClose }: Props) {
  const t = useTranslation().search.view;
  const primary = primaryOf(actions);
  const entries: MenuEntry[] = [
    ...actions.map((action) => ({ kind: "action" as const, key: `action:${action.id}`, action })),
    ...sendToTargets.map((target) => ({ kind: "sendTo" as const, key: `intent:${target.plugin}:${target.command}`, target })),
  ];
  const [selected, setSelected] = useState(() => Math.max(0, primary ? actions.indexOf(primary) : 0));
  const clamped = entries.length > 0 ? Math.min(selected, entries.length - 1) : 0;
  const listRef = useRef<HTMLUListElement>(null);

  useEffect(() => {
    listRef.current?.focus();
  }, []);

  const trigger = (entry: MenuEntry | undefined) => {
    if (!entry) return;
    if (entry.kind === "action") onRun(entry.action);
    else onSendTo?.(entry.target);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape" || ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k")) {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      event.stopPropagation();
      if (entries.length > 0) setSelected((clamped + (event.key === "ArrowDown" ? 1 : -1) + entries.length) % entries.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      event.stopPropagation();
      trigger(entries[clamped]);
    }
  };

  return (
    <div className="search-view__overlay" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div className="search-view__actions" role="dialog" aria-label={t.actions}>
        <div className="search-view__actions-title">{t.actions}</div>
        {entries.length === 0 ? (
          <p className="search-view__actions-empty">{t.noActions}</p>
        ) : (
          <ul
            ref={listRef}
            className="search-view__actions-list"
            role="menu"
            tabIndex={-1}
            aria-activedescendant={`search-view-action-${clamped}`}
            onKeyDown={onKeyDown}
          >
            {actions.map((action, index) => (
              <li
                key={`action:${action.id}`}
                id={`search-view-action-${index}`}
                className={`search-view__action${index === clamped ? " search-view__action--selected" : ""}${action.style === "destructive" ? " search-view__action--destructive" : ""}`}
                role="menuitem"
                onMouseMove={() => index !== clamped && setSelected(index)}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => onRun(action)}
              >
                {action.icon ? <ViewIcon icon={action.icon} plugin={plugin} /> : <span className="search-view__action-spacer" aria-hidden="true" />}
                <span className="search-view__action-title">{textOf(action.title, locale)}</span>
                <kbd className="search-view__kbd">{action === primary ? (mac ? "↩" : "Enter") : shortcutLabel(action.shortcut, mac)}</kbd>
              </li>
            ))}
            {sendToTargets.length > 0 && (
              <>
                <li className="search-view__actions-section" role="presentation">
                  {t.sendTo}
                </li>
                {sendToTargets.map((target, offset) => {
                  const index = actions.length + offset;
                  const pluginLabel = target.pluginName ? textOf(target.pluginName, locale) : target.plugin;
                  return (
                    <li
                      key={`intent:${target.plugin}:${target.command}`}
                      id={`search-view-action-${index}`}
                      className={`search-view__action${index === clamped ? " search-view__action--selected" : ""}`}
                      role="menuitem"
                      onMouseMove={() => index !== clamped && setSelected(index)}
                      onMouseDown={(event) => event.preventDefault()}
                      onClick={() => onSendTo?.(target)}
                    >
                      <Send size={13} strokeWidth={1.8} absoluteStrokeWidth className="search-view__action-send-icon" aria-hidden="true" />
                      <span className="search-view__action-title">{textOf(target.title, locale)}</span>
                      <span className="search-view__action-source">{pluginLabel}</span>
                    </li>
                  );
                })}
              </>
            )}
          </ul>
        )}
      </div>
    </div>
  );
}
