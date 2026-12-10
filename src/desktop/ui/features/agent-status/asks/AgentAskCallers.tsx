import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useTranslation } from "../../../i18n";
import { callerKey } from "./askModel";
import { useAskCallers } from "./callers";

export function AgentAskCallers() {
  const t = useTranslation();
  const text = t.settings.agent.askCallers;
  const { callers, revoke } = useAskCallers();
  if (callers.length === 0) return null;
  return (
    <SettingsGroup title={text.title} footer={<SettingsFootnote text={text.hint} />}>
      {callers.map((caller) => {
        const key = callerKey(caller);
        return (
          <SettingsRow
            key={key}
            searchable={false}
            className="agent-ask-caller"
            title={caller.name}
            description={caller.cwd ?? text.anyFolder}
            control={
              <button className="settings-button" type="button" aria-label={`${text.revoke} · ${caller.name}`} onClick={() => revoke(key)}>
                {text.revoke}
              </button>
            }
          />
        );
      })}
    </SettingsGroup>
  );
}
