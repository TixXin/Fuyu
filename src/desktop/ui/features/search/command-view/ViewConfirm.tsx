import { useEffect, useRef } from "react";
import type { ViewAction } from "@fuyu/plugin-services";
import { useTranslation } from "../../../i18n";
import { textOf, type ViewLocale } from "./viewModel.ts";
import "./ViewActionPanel.css";

type Props = { action: ViewAction; locale: ViewLocale; onConfirm: () => void; onCancel: () => void };

export function ViewConfirm({ action, locale, onConfirm, onCancel }: Props) {
  const t = useTranslation().search.view;
  const confirmRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    confirmRef.current?.focus();
  }, []);
  const confirm = action.confirm;
  return (
    <div
      className="search-view__overlay"
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        onCancel();
      }}
    >
      <div className="search-view__confirm" role="alertdialog" aria-label={textOf(confirm?.title, locale)}>
        <div className="search-view__confirm-title">{textOf(confirm?.title, locale)}</div>
        {confirm?.message !== undefined && <p className="search-view__confirm-message">{textOf(confirm.message, locale)}</p>}
        <div className="search-view__confirm-buttons">
          <button className="search-view__button" type="button" onClick={onCancel}>
            {t.cancel}
          </button>
          <button
            ref={confirmRef}
            className={`search-view__button search-view__button--primary${action.style === "destructive" ? " search-view__button--destructive" : ""}`}
            type="button"
            onClick={onConfirm}
          >
            {textOf(action.title, locale) || t.confirm}
          </button>
        </div>
      </div>
    </div>
  );
}
