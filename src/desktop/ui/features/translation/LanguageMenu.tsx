import { ChevronDown } from "lucide-react";
import { RowMenu, type RowMenuItem } from "../../components/list/RowMenu";
import "./LanguageMenu.css";

export type LanguageOption<T extends string> = {
  value: T;
  label: string;
};

export function LanguageMenu<T extends string>({
  id,
  value,
  options,
  ariaLabel,
  disabled = false,
  buttonClassName,
  menuWidth = 184,
  onChange,
}: {
  id?: string;
  value: T;
  options: readonly LanguageOption<T>[];
  ariaLabel: string;
  disabled?: boolean;
  buttonClassName: string;
  menuWidth?: number;
  onChange: (value: T) => void;
}) {
  const currentLabel = options.find((option) => option.value === value)?.label ?? "";
  const summary = currentLabel ? `${ariaLabel} · ${currentLabel}` : ariaLabel;
  const items: RowMenuItem[] = options.map((option) => ({
    key: option.value,
    label: option.label,
    selected: option.value === value,
    dataMenuItem: option.value,
    onSelect: () => {
      if (option.value !== value) onChange(option.value);
    },
  }));

  return (
    <RowMenu
      id={id}
      label={summary}
      dataTooltip={summary}
      tooltip={false}
      disabled={disabled}
      align="start"
      width={menuWidth}
      noWindowDrag
      selection="radio"
      buttonClassName={buttonClassName}
      items={items}
    >
      <span className="translation-lang-trigger__label">{currentLabel}</span>
      <ChevronDown size={12} strokeWidth={2.2} className="translation-lang-trigger__caret" aria-hidden="true" />
    </RowMenu>
  );
}
