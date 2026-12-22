import type { ReactNode, Ref } from "react";
import "./SettingsLinkButton.css";

export function SettingsLinkButton({
  children,
  tone = "accent",
  disabled = false,
  ref,
  onClick,
}: {
  children: ReactNode;
  tone?: "accent" | "danger";
  disabled?: boolean;
  ref?: Ref<HTMLButtonElement>;
  onClick: () => void;
}) {
  return (
    <button
      ref={ref}
      className={tone === "danger" ? "settings-link-button settings-link-button--danger" : "settings-link-button"}
      type="button"
      disabled={disabled}
      onClick={onClick}
    >
      {children}
    </button>
  );
}
