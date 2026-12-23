import { useState } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useErrorText, useTranslation } from "../../../i18n";
import { BALANCE_SWITCH, readsBalance } from "../../../lib/agent-usage/balance";
import { setBuiltinConfig } from "../../plugin-kernel/builtinSwitches";
import { useBuiltinConfig } from "../../plugin-kernel/useBuiltinPlugins";
import "./WorkbuddyBalanceSettings.css";

const HOME = "claude-usage";

export function WorkbuddyBalanceSettings() {
  const text = useTranslation().claudeUsage.balance.settings;
  const on = readsBalance(useBuiltinConfig(HOME));
  const errorText = useErrorText();
  const [failure, setFailure] = useState<string | null>(null);
  const save = (next: boolean) =>
    void setBuiltinConfig(HOME, BALANCE_SWITCH, next ? null : false).then(() => setFailure(null), (reason: unknown) => setFailure(errorText(reason)));

  return (
    <SettingsGroup title={text.title} footer={failure ? <p className="workbuddy-balance__alert" role="alert">{text.unsaved} {failure}</p> : undefined}>
      <SettingsToggleRow title={text.toggle} description={text.description} checked={on} onChange={save} />
    </SettingsGroup>
  );
}
