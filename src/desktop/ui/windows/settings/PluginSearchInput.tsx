import { Search, X } from "lucide-react";
import { isImeKey } from "../../lib/imeKey";

export function PluginSearchInput({ query, placeholder, clearLabel, disabled = false, onChange }: {
  query: string;
  disabled?: boolean;
  placeholder: string;
  clearLabel: string;
  onChange: (next: string) => void;
}) {
  return (
    <label className="plugin-search">
      <Search size={13} strokeWidth={2.2} aria-hidden="true" />
      <input
        type="search"
        value={query}
        disabled={disabled}
        placeholder={placeholder}
        aria-label={placeholder}
        onChange={(event) => onChange(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (isImeKey(event)) return;
          if (event.key === "Escape" && query) {
            event.preventDefault();
            onChange("");
          }
        }}
      />
      {query ? (
        <button className="plugin-search__clear" type="button" aria-label={clearLabel} title={clearLabel} onClick={() => onChange("")}>
          <X size={12} strokeWidth={2.2} aria-hidden="true" />
        </button>
      ) : null}
    </label>
  );
}
