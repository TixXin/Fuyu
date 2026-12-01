import type { Context } from "@fuyu/plugin-base";
import { useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import { InstallPanel, isInstalling } from "./install.tsx";
import {
  IDLE_INSTALL,
  LIMIT_OPTIONS,
  METHODS,
  normalizePath,
  type FileSearchSettings,
  type FileSearchState,
  type MacScope,
  type ToolPath,
} from "./model.ts";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { text } from "./text.ts";
import { useFileSearchState } from "./useFileSearch.ts";
import "./settings.css";

type Patch = (patch: Partial<FileSearchSettings>) => void;
type FlagKey = "showRecent" | "rememberQuery" | "autoCollapse";

function Group({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="fuyu-fs-set__group">
      <h3 className="fuyu-fs-set__title">{title}</h3>
      {hint && <p className="fuyu-fs-set__hint">{hint}</p>}
      {children}
    </div>
  );
}

function Segmented<T extends string | number>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly (readonly [T, string])[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="fuyu-fs-set__row">
      <span className="fuyu-fs-set__label">{label}</span>
      <div className="fuyu-fs-set__seg" role="radiogroup" aria-label={label}>
        {options.map(([option, name]) => (
          <button
            key={String(option)}
            type="button"
            role="radio"
            aria-checked={option === value}
            className={option === value ? "fuyu-fs-set__seg-item is-on" : "fuyu-fs-set__seg-item"}
            onClick={() => onChange(option)}
          >
            {name}
          </button>
        ))}
      </div>
    </div>
  );
}

function Flag({ name, label, settings, patch }: { name: FlagKey; label: string; settings: FileSearchSettings; patch: Patch }) {
  return (
    <label className="fuyu-fs-set__check">
      <input type="checkbox" checked={settings[name]} onChange={(event) => patch({ [name]: event.target.checked })} />
      <span>{label}</span>
    </label>
  );
}

function pathStatus(info: ToolPath | undefined, notFound: string): { message: string; warn: boolean } | null {
  if (!info) return null;
  if (info.customMissing) return { message: info.path ? text.pathMissingFallback(info.path) : text.pathMissing, warn: true };
  if (info.path) return { message: text.pathUsing(info.path), warn: false };
  return { message: notFound, warn: true };
}

function PathField({
  label,
  value,
  info,
  notFound,
  onCommit,
}: {
  label: string;
  value: string;
  info: ToolPath | undefined;
  notFound: string;
  onCommit: (value: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (normalizePath(draft) !== value) onCommit(draft);
  };
  const status = pathStatus(info, notFound);
  return (
    <label className="fuyu-fs-set__field">
      <span className="fuyu-fs-set__label">{label}</span>
      <input
        className="fuyu-fs-set__input"
        value={draft}
        placeholder={text.pathPlaceholder}
        spellCheck={false}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit();
        }}
      />
      {status && <span className={status.warn ? "fuyu-fs-set__hint is-warn" : "fuyu-fs-set__hint"}>{status.message}</span>}
    </label>
  );
}

function ToolsGroup({ state, patch, invoke }: { state: FileSearchState; patch: Patch; invoke: (method: string) => void }) {
  const { settings, paths } = state;
  const install = state.install ?? IDLE_INSTALL;
  const missing = !paths?.everything.path || !paths?.es.path;
  const showInstall = missing || isInstalling(install) || install.phase === "failed" || install.phase === "no-winget";
  return (
    <Group title={text.settingsTools} hint={text.settingsToolsHint}>
      <PathField
        label={text.everythingPath}
        value={settings.everythingPath}
        info={paths?.everything}
        notFound={text.everythingNotFound}
        onCommit={(everythingPath) => patch({ everythingPath })}
      />
      <PathField
        label={text.esPath}
        value={settings.esPath}
        info={paths?.es}
        notFound={text.esNotFound}
        onCommit={(esPath) => patch({ esPath })}
      />
      {showInstall && (
        <>
          <InstallPanel install={install} esOnly={Boolean(paths?.everything.path)} onInstall={() => invoke(METHODS.install)} />
          <div className="fuyu-fs-set__actions">
            <button type="button" className="fuyu-fs-set__button" onClick={() => invoke(METHODS.openDownload)}>
              {text.download}
            </button>
          </div>
        </>
      )}
    </Group>
  );
}

const scopes = (): readonly (readonly [MacScope, string])[] => [
  ["home", text.scopeHome],
  ["common", text.scopeCommon],
  ["all", text.scopeAll],
];

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function FileSearchSection() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error, setSettings, invoke } = useFileSearchState(ctx);
    const { settings, backend } = state;
    const engineHint =
      backend === "everything" ? text.settingsEngineHintWin : backend === "spotlight" ? text.settingsEngineHintMac : undefined;
    return (
      <section className="fuyu-fs-set">
        <Group title={text.settingsSearch} hint={engineHint}>
          {backend === "spotlight" && (
            <Segmented
              label={text.settingsScope}
              value={settings.macScope}
              options={scopes()}
              onChange={(macScope) => setSettings({ macScope })}
            />
          )}
          <Segmented
            label={text.settingsLimit}
            value={settings.resultLimit}
            options={LIMIT_OPTIONS.map((n) => [n, String(n)] as const)}
            onChange={(resultLimit) => setSettings({ resultLimit })}
          />
        </Group>
        {backend === "everything" && <ToolsGroup state={state} patch={setSettings} invoke={invoke} />}
        <Group title={text.settingsBehavior}>
          <Flag name="showRecent" label={text.settingsShowRecent} settings={settings} patch={setSettings} />
          <Flag name="rememberQuery" label={text.settingsRememberQuery} settings={settings} patch={setSettings} />
          <Flag name="autoCollapse" label={text.settingsAutoCollapse} settings={settings} patch={setSettings} />
        </Group>
        {error && <p className="fuyu-fs-set__hint is-warn">{error}</p>}
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", { id: "@fuyu/file-search", category: "pluginsV3", component: FileSearchSection });
}
