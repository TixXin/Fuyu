import { createContext, useContext } from "react";
import { RefreshCw } from "lucide-react";
import { useTranslation } from "../../../i18n";
import "./WorkbuddyRefresh.css";

export type WorkbuddyRefreshState = {
  refresh: () => void;
  refreshing: boolean;
};

export const WorkbuddyRefreshContext = createContext<WorkbuddyRefreshState | null>(null);

export function WorkbuddyRefreshButton({ variant = "icon" }: { variant?: "icon" | "card" }) {
  const ctx = useContext(WorkbuddyRefreshContext);
  const label = useTranslation().common.refresh;
  if (!ctx) return null;
  const className = variant === "card"
    ? "workbuddy-refresh workbuddy-refresh--card"
    : "workbuddy-refresh workbuddy-refresh--icon";
  return (
    <button
      type="button"
      className={className}
      data-window-drag="false"
      disabled={ctx.refreshing}
      aria-busy={ctx.refreshing}
      aria-label={label}
      title={label}
      onClick={(event) => {
        event.stopPropagation();
        ctx.refresh();
      }}
    >
      <RefreshCw size={variant === "card" ? 11 : 12} strokeWidth={2.2} aria-hidden="true" />
      {variant === "card" && <span>{label}</span>}
    </button>
  );
}
