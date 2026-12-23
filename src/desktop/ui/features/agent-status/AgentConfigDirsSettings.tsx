import { useEffect, useMemo, useState } from "react";
import { ChevronDown, ChevronUp, FolderOpen, RotateCcw } from "lucide-react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { useErrorText, useTranslation } from "../../i18n";
import { AgentProviderIcon } from "./AgentProviderIcon";
import "./AgentConfigDirsSettings.css";
import {
  getAgentConfigDirs,
  pickAgentConfigDir,
  resetAgentConfigDirs,
  setAgentConfigDir,
  type AgentConfigDirEntry,
} from "./config-dirs/api";
import { AGENT_PROVIDER_LABELS } from "./status";

function ConfigDirRow({
  entry,
  busy,
  onSave,
}: {
  entry: AgentConfigDirEntry;
  busy: boolean;
  onSave: (provider: string, path: string | null) => Promise<void>;
}) {
  const text = useTranslation().settings.agent.configDirs;
  const label = (AGENT_PROVIDER_LABELS as Record<string, string>)[entry.provider] ?? entry.provider;
  const [draft, setDraft] = useState(entry.overridePath ?? "");

  useEffect(() => {
    setDraft(entry.overridePath ?? "");
  }, [entry.overridePath]);

  const dirty = draft.trim() !== (entry.overridePath ?? "");
  const sourceBadge =
    entry.source === "override"
      ? text.sourceOverride
      : entry.source === "env" && entry.envVar
        ? text.sourceEnv(entry.envVar)
        : text.sourceDefault;
  const sourceTone = entry.source === "override" ? "custom" : entry.source === "env" ? "env" : "muted";

  const commit = () => {
    const trimmed = draft.trim();
    void onSave(entry.provider, trimmed ? trimmed : null);
  };

  const browse = async () => {
    const picked = await pickAgentConfigDir(text.browseTitle(label), entry.exists ? entry.effectivePath : undefined);
    if (picked) {
      setDraft(picked);
      await onSave(entry.provider, picked);
    }
  };

  return (
    <li className="agent-config-dirs__row" data-config-dir-provider={entry.provider} data-config-dir-source={entry.source}>
      <div className="agent-config-dirs__head">
        <span className="agent-config-dirs__agent">
          <AgentProviderIcon provider={entry.provider} size={15} />
          <strong>{label}</strong>
        </span>
        <div className="agent-config-dirs__badges">
          <span className={`agent-config-dirs__badge agent-config-dirs__badge--${sourceTone}`} data-config-dir-badge>
            {sourceBadge}
          </span>
          {!entry.exists ? (
            <span className="agent-config-dirs__badge agent-config-dirs__badge--warn" data-config-dir-missing>
              {text.missingBadge}
            </span>
          ) : null}
        </div>
      </div>
      <div className="agent-config-dirs__controls">
        <input
          className="agent-config-dirs__input"
          type="text"
          value={draft}
          disabled={busy}
          placeholder={text.placeholder(entry.defaultPath)}
          aria-label={label}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && dirty && !busy) {
              event.preventDefault();
              commit();
            }
          }}
        />
        {dirty ? (
          <button
            className="agent-config-dirs__btn agent-config-dirs__btn--primary"
            type="button"
            disabled={busy}
            data-action="save-config-dir"
            onClick={commit}
          >
            {busy ? text.saving : text.save}
          </button>
        ) : null}
        <button
          className="agent-config-dirs__btn"
          type="button"
          disabled={busy}
          data-action="browse-config-dir"
          onClick={() => void browse()}
        >
          <FolderOpen size={12} strokeWidth={2.2} aria-hidden="true" />
          {text.browse}
        </button>
        {entry.overridePath ? (
          <button
            className="agent-config-dirs__btn agent-config-dirs__btn--ghost"
            type="button"
            disabled={busy}
            data-action="reset-config-dir"
            onClick={() => void onSave(entry.provider, null)}
          >
            <RotateCcw size={12} strokeWidth={2.2} aria-hidden="true" />
            {text.reset}
          </button>
        ) : null}
      </div>
      {entry.source !== "default" ? (
        <div className="agent-config-dirs__effective">
          <code>{entry.effectivePath}</code>
        </div>
      ) : null}
    </li>
  );
}

export function AgentConfigDirsSettings() {
  const text = useTranslation().settings.agent.configDirs;
  const errorText = useErrorText();
  const [entries, setEntries] = useState<AgentConfigDirEntry[] | null>(null);
  const [busyProvider, setBusyProvider] = useState<string | null>(null);
  const [resettingAll, setResettingAll] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    getAgentConfigDirs()
      .then((list) => {
        if (!cancelled) setEntries(list);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(errorText(reason));
      });
    return () => {
      cancelled = true;
    };
  }, [errorText]);

  const { primary, rest, customCount } = useMemo(() => {
    const list = entries ?? [];
    const custom = list.filter((item) => item.source === "override").length;
    const shown: AgentConfigDirEntry[] = [];
    const hidden: AgentConfigDirEntry[] = [];
    for (const item of list) {
      if (item.source !== "default" || item.exists) {
        shown.push(item);
      } else {
        hidden.push(item);
      }
    }
    if (shown.length === 0) {
      return { primary: list.slice(0, 4), rest: list.slice(4), customCount: custom };
    }
    return { primary: shown, rest: hidden, customCount: custom };
  }, [entries]);

  const showFailure = async (reason: unknown) => {
    setError(errorText(reason));
    const current = await getAgentConfigDirs().catch(() => null);
    if (current) setEntries(current);
  };

  const handleSave = async (provider: string, path: string | null) => {
    setBusyProvider(provider);
    setError(null);
    try {
      const next = await setAgentConfigDir(provider, path);
      setEntries(next);
    } catch (reason) {
      await showFailure(reason);
    } finally {
      setBusyProvider(null);
    }
  };

  const handleResetAll = async () => {
    if (resettingAll) return;
    setResettingAll(true);
    setError(null);
    try {
      const next = await resetAgentConfigDirs();
      setEntries(next);
    } catch (reason) {
      await showFailure(reason);
    } finally {
      setResettingAll(false);
    }
  };

  const visible = expanded ? [...primary, ...rest] : primary;

  return (
    <SettingsGroup
      title={text.title}
      hint={text.hint}
      footer={
        <>
          {error ? (
            <p className="agent-config-dirs__alert" role="alert" data-config-dir-error>
              {error}
            </p>
          ) : null}
        </>
      }
    >
      <div className="agent-config-dirs" data-agent-config-dirs>
        <div className="agent-config-dirs__bar">
          <span className="agent-config-dirs__summary" data-config-dir-summary>
            {customCount > 0 ? text.overrideCount(customCount) : text.allDefault}
          </span>
          {customCount > 0 ? (
            <button
              className="agent-config-dirs__btn agent-config-dirs__btn--ghost"
              type="button"
              disabled={resettingAll || busyProvider !== null}
              data-action="reset-all-config-dirs"
              onClick={() => void handleResetAll()}
            >
              <RotateCcw size={12} strokeWidth={2.2} aria-hidden="true" />
              {text.resetAll}
            </button>
          ) : null}
        </div>
        {entries ? (
          <ul className="agent-config-dirs__list">
            {visible.map((entry) => (
              <ConfigDirRow
                key={entry.provider}
                entry={entry}
                busy={resettingAll || busyProvider === entry.provider}
                onSave={handleSave}
              />
            ))}
          </ul>
        ) : null}
        {rest.length > 0 ? (
          <button
            className="agent-config-dirs__more"
            type="button"
            aria-expanded={expanded}
            data-action="toggle-more-config-dirs"
            onClick={() => setExpanded((value) => !value)}
          >
            {expanded ? <ChevronUp size={13} strokeWidth={2.2} aria-hidden="true" /> : <ChevronDown size={13} strokeWidth={2.2} aria-hidden="true" />}
            {expanded ? text.showLess : text.showMore(rest.length)}
          </button>
        ) : null}
      </div>
    </SettingsGroup>
  );
}
