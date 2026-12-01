import { Bot, Terminal } from "lucide-react";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsIconTitle } from "../../components/settings/SettingsIconTitle";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useFlash } from "../../components/settings/useFlash";
import { useErrorText, useTranslation } from "../../i18n";
import type { McpClient, McpClientState } from "./api";
import { LocalApiCopyButton } from "./LocalApiCopyButton";
import { useMcpSetup } from "./useMcpSetup";
import "./McpSetup.css";

const CLIENT_NAMES: Record<McpClient, string> = { claudeCode: "Claude Code", codex: "Codex", cursor: "Cursor" };

export function McpSetup({ disabled = false }: { disabled?: boolean }) {
  const t = useTranslation().settings.localApi.mcp;
  const errorText = useErrorText();
  const { setup, busy, error, run } = useMcpSetup(!disabled);
  const [copied, flashCopied] = useFlash<true>();
  const command = setup?.command ?? null;
  const copy = () => {
    if (command) void navigator.clipboard.writeText(command).then(() => flashCopied(true), () => flashCopied(null));
  };
  const status = (item: McpClientState) => {
    if (busy === item.client) return t.working;
    if (item.state === "installed") return t.installed;
    if (item.state === "other") return t.other;
    return item.detected ? t.missing : `${t.missing} · ${t.notDetected}`;
  };

  return (
    <SettingsGroup title={t.title} footer={<SettingsFootnote text={error ? errorText(error) : t.hint} />}>
      <SettingsRow
        title={<SettingsIconTitle icon={<Terminal size={14} strokeWidth={2} />}>{t.command}</SettingsIconTitle>}
        description={
          command ? (
            <>
              <span className="settings-row__mono" data-search="off">{command}</span>
              <br />
              {t.commandHint}
            </>
          ) : setup ? (
            t.commandMissing
          ) : null
        }
        control={<LocalApiCopyButton copied={copied === true} disabled={disabled || !command} onClick={copy} />}
      />
      {(setup?.clients ?? []).map((item) => (
        <SettingsRow
          key={item.client}
          title={<SettingsIconTitle icon={<Bot size={14} strokeWidth={2} />}>{CLIENT_NAMES[item.client]}</SettingsIconTitle>}
          description={
            <>
              {status(item)}
              <br />
              <span className="settings-row__mono">{item.configPath}</span>
            </>
          }
          searchable={false}
          control={
            <span className="local-api-mcp__actions">
              {item.state !== "missing" ? (
                <SettingsLinkButton tone="danger" disabled={disabled || busy !== null} onClick={() => run(item.client, false)}>
                  {t.remove}
                </SettingsLinkButton>
              ) : null}
              {item.state !== "installed" ? (
                <button className="settings-button" type="button" disabled={disabled || busy !== null || !command} onClick={() => run(item.client, true)}>
                  {item.state === "other" ? t.update : t.add}
                </button>
              ) : null}
            </span>
          }
        />
      ))}
    </SettingsGroup>
  );
}
