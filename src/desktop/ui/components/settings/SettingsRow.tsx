import { isValidElement, useContext, type ReactNode } from "react";
import { useTranslation } from "../../i18n";
import { SettingsGroupTitleContext } from "./SettingsGroup";
import { SettingsInfoHint } from "./SettingsInfoHint";
import { useRowChanged } from "./changedRowsContext";
import { useSettingsWhatsNew } from "./whatsNewContext";
import "./SettingsRow.css";

function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (isValidElement<{ children?: ReactNode }>(node)) return textOf(node.props.children);
  return "";
}

export function SettingsRow({
  title,
  hint,
  description,
  control,
  labelFor,
  indent = false,
  searchable = true,
  since,
  className,
  children,
}: {
  title: ReactNode;
  hint?: ReactNode;
  description?: ReactNode;
  control?: ReactNode;
  labelFor?: string;
  indent?: boolean | 2 | 3;
  searchable?: boolean;
  since?: string;
  className?: string;
  children?: ReactNode;
}) {
  const { isNew } = useSettingsWhatsNew();
  const group = useContext(SettingsGroupTitleContext);
  const text = useTranslation().settings;
  const badge = text.categories.whatsNew.badge;
  const titleText = textOf(title).replace(/\s+/g, " ").trim();
  const hintText = textOf(hint).replace(/\s+/g, " ").trim();
  const showNew = isNew(since, { group, title: titleText });
  const changed = useRowChanged(titleText, searchable);
  const titleNode = labelFor ? (
    <label className="settings-row__title" htmlFor={labelFor}>{title}</label>
  ) : (
    <span className="settings-row__title">{title}</span>
  );
  return (
    <div
      className={className ? `${rowClass(indent)} ${className}` : rowClass(indent)}
      data-search={searchable ? undefined : "off"}
      data-search-hint={hintText || undefined}
      data-since={since || undefined}
    >
      <div className="settings-row__main">
        <div className="settings-row__text">
          {showNew || changed || hint ? (
            <span className="settings-row__heading">
              {titleNode}
              {changed ? <span className="settings-row__changed" role="img" aria-label={text.changed.mark} title={text.changed.mark} /> : null}
              {hint ? <SettingsInfoHint content={hint} /> : null}
              {showNew ? <span className="settings-row__new">{badge}</span> : null}
            </span>
          ) : titleNode}
          {description ? <span className="settings-row__description">{description}</span> : null}
        </div>
        {control ? <div className="settings-row__control">{control}</div> : null}
      </div>
      {children}
    </div>
  );
}

function rowClass(indent: boolean | 2 | 3) {
  if (!indent) return "settings-row";
  return indent === true ? "settings-row settings-row--indent" : `settings-row settings-row--indent settings-row--indent-${indent}`;
}
