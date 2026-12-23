import { Settings2 } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { runIslandAction } from "../../plugin-kernel/useIslandContributions";
import { OPEN_BALANCE_SETTINGS_ACTION } from "../plugin/widgets.ts";
import "./CreditsLink.css";

export function BalanceSettingsLink() {
  const text = useTranslation().agent.usage.available;
  return (
    <button
      type="button"
      className="agent-credits-link agent-credits-link--card"
      data-window-drag="false"
      data-balance-settings=""
      onClick={(event) => {
        event.stopPropagation();
        runIslandAction(OPEN_BALANCE_SETTINGS_ACTION);
      }}
    >
      <span>{text.openSettings}</span>
      <Settings2 size={11} strokeWidth={2.2} aria-hidden="true" />
    </button>
  );
}
