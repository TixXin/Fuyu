import type { ReactNode } from "react";

export function ActionField({ label, htmlFor, hint, invalid = false, wide = false, children }: { label: string; htmlFor?: string; hint?: string; invalid?: boolean; wide?: boolean; children: ReactNode }) {
  return (
    <div className={`actions-field${wide ? " actions-field--wide" : ""}`} data-invalid={invalid || undefined}>
      {htmlFor ? (
        <label className="actions-field__label" htmlFor={htmlFor}>
          {label}
        </label>
      ) : (
        <span className="actions-field__label">{label}</span>
      )}
      {children}
      {hint ? <span className="actions-field__hint">{hint}</span> : null}
    </div>
  );
}
