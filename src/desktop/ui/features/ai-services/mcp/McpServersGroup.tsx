import { useCallback, useState } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { useFlash } from "../../../components/settings/useFlash";
import { useErrorText, useTranslation } from "../../../i18n";
import type { McpServerView } from "./api.ts";
import { McpServerEditor } from "./McpServerEditor";
import { draftFromServer, draftToInput, emptyDraft, serverSummary, type McpDraft } from "./mcpForm.ts";
import { useMcpServers } from "./useMcpServers.ts";
import "./McpServers.css";

type Sources = Record<"claude-code" | "codex" | "cursor", string>;
const sourceLabel = (sources: Sources, source: string | null) => (source && source in sources ? sources[source as keyof Sources] : null);

export function McpServersGroup() {
  const text = useTranslation().settings.translation.mcp;
  const errorText = useErrorText();
  const [error, setError] = useState<string | null>(null);
  const [notice, flash] = useFlash<string>();
  const [draft, setDraft] = useState<McpDraft | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const onError = useCallback((failure: unknown) => setError(errorText(failure)), [errorText]);
  const { servers, busy, save, remove, importAll } = useMcpServers(onError);

  const submit = async () => {
    if (!draft) return;
    setError(null);
    if (await save(draftToInput(draft))) {
      setDraft(null);
      flash(text.saved);
    }
  };
  const toggle = (server: McpServerView, enabled: boolean) => {
    setError(null);
    void save(draftToInput({ ...draftFromServer(server), enabled }));
  };
  const runImport = async () => {
    setError(null);
    const result = await importAll();
    if (result) flash(result.added.length ? text.imported(result.added.length, result.skipped.length) : text.importedNone);
  };
  const action = (
    <span className="mcp-servers__header-actions">
      <SettingsLinkButton disabled={busy} onClick={() => void runImport()}>{text.import}</SettingsLinkButton>
      <SettingsLinkButton disabled={busy || draft !== null} onClick={() => setDraft(emptyDraft())}>{text.add}</SettingsLinkButton>
    </span>
  );

  return (
    <SettingsGroup title={text.title} hint={text.hint} action={action}>
      <div className="mcp-servers" data-mcp-servers>
        {notice ? <p className="mcp-servers__notice" role="status">{notice}</p> : null}
        {error && !draft ? <p className="mcp-servers__error" role="alert">{error}</p> : null}
        {servers && servers.length === 0 && !draft ? <p className="mcp-servers__empty">{text.empty}</p> : null}
        {servers && servers.length > 0 ? (
          <ul className="mcp-servers__list">
            {servers.map((server) => (
              <li key={server.id} className={`mcp-servers__item${server.enabled ? "" : " mcp-servers__item--off"}`} data-mcp-server={server.id}>
                <div className="mcp-servers__meta">
                  <span className="mcp-servers__name-row">
                    <span className="mcp-servers__name">{server.name}</span>
                    <span className="mcp-servers__badge">{server.transport === "http" ? "HTTP" : "stdio"}</span>
                    {sourceLabel(text.sources, server.source) ? <span className="mcp-servers__source">{sourceLabel(text.sources, server.source)}</span> : null}
                  </span>
                  <span className="mcp-servers__summary" title={serverSummary(server)}>{serverSummary(server)}</span>
                  {server.plugins.length ? <span className="mcp-servers__used">{text.usedBy(server.plugins.length)}</span> : null}
                </div>
                <div className="mcp-servers__actions">
                  <SettingsSwitch id={`mcp-server-${server.id}`} checked={server.enabled} disabled={busy} ariaLabel={text.enabledLabel(server.name)} onChange={(enabled) => toggle(server, enabled)} />
                  <SettingsLinkButton disabled={busy || draft !== null} onClick={() => setDraft(draftFromServer(server))}>{text.edit}</SettingsLinkButton>
                  <SettingsLinkButton
                    tone="danger"
                    disabled={busy}
                    onClick={() => {
                      if (removing !== server.id) return setRemoving(server.id);
                      setRemoving(null);
                      void remove(server.id);
                    }}
                  >
                    {removing === server.id ? text.confirmRemove : text.remove}
                  </SettingsLinkButton>
                </div>
              </li>
            ))}
          </ul>
        ) : null}
        {draft ? (
          <McpServerEditor
            draft={draft}
            setDraft={setDraft}
            busy={busy}
            error={error}
            onSave={() => void submit()}
            onCancel={() => {
              setDraft(null);
              setError(null);
            }}
          />
        ) : null}
      </div>
    </SettingsGroup>
  );
}
