import { useCallback, useEffect, useId, useState } from "react";
import { RotateCcw } from "lucide-react";
import { pluginConfigV1, type PluginConfigEntry, type PluginConfigValues } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { SchemaFieldRow } from "./plugin-schema/SchemaFieldRow";
import { isFieldVisible, type SchemaField, type SchemaJson } from "./plugin-schema/schemaFields";
import "./PluginsSettingsPage.css";
import "./PluginMarketTab.css";
import "./plugin-schema/PluginSchemaForm.css";

const pluginConfigClient = windowServices.get(pluginConfigV1);

function fileProblemOf(failure: unknown): "unreadable" | "damaged" | null {
  const code = (failure as { code?: unknown } | null)?.code;
  if (code === "file-damaged") return "damaged";
  return code === "file-unreadable" ? "unreadable" : null;
}

export function PluginSchemaForm({ pluginId }: { pluginId: string }) {
  const { locale } = useLocale();
  const pluginHostText = useTranslation().settings.pluginHost;
  const copy = pluginHostText.schemaForm;
  const ignoredCopy = pluginHostText.page.detail.diagnosis.codes["config-ignored"];
  const errorText = useErrorText();
  const baseId = useId();

  const [entry, setEntry] = useState<PluginConfigEntry | null>(null);
  const [savingKey, setSavingKey] = useState<string | null>(null);
  const [resetting, setResetting] = useState(false);
  const [validationError, setValidationError] = useState<string | null>(null);
  const [fileProblem, setFileProblem] = useState<"unreadable" | "damaged" | null>(null);

  useEffect(() => {
    let live = true;
    const load = () => {
      void pluginConfigClient
        .get({ id: pluginId })
        .then((res) => {
          if (!live) return;
          setEntry(res);
          setFileProblem(null);
        })
        .catch((failure: unknown) => {
          if (!live) return;
          setEntry(null);
          setFileProblem(fileProblemOf(failure));
        });
    };
    load();
    const offWatch = windowServices.watch(load);
    const offChanged = pluginConfigClient.on("changed", (data) => {
      if (!live || data.id !== pluginId) return;
      setEntry((prev) => (prev ? { ...prev, values: data.values } : prev));
      load();
    });
    return () => {
      live = false;
      offWatch();
      void offChanged();
    };
  }, [pluginId]);

  const run = useCallback(
    (key: string | null, call: () => Promise<PluginConfigEntry>) => {
      if (key === null) setResetting(true);
      else setSavingKey(key);
      setValidationError(null);
      void call()
        .then((res) => {
          setEntry(res);
          setFileProblem(null);
        })
        .catch((failure: unknown) => {
          const problem = fileProblemOf(failure);
          setValidationError(problem ? copy[problem] : errorText(failure));
        })
        .finally(() => {
          if (key === null) setResetting(false);
          else setSavingKey(null);
        });
    },
    [copy, errorText],
  );

  if (!entry && fileProblem) {
    return (
      <section className="plugin-panel__schema-form" data-plugin-schema-form={pluginId}>
        <div className="plugin-panel__subhead">
          <h4 className="plugin-panel__subheading">{copy.heading}</h4>
          {fileProblem === "damaged" ? (
            <button className="plugin-panel__btn" type="button" disabled={resetting} data-action="reset-plugin-config" onClick={() => run(null, () => pluginConfigClient.reset({ id: pluginId }))}>
              <RotateCcw size={12} strokeWidth={2.2} aria-hidden="true" />
              <span>{resetting ? copy.resettingBtn : copy.resetBtn}</span>
            </button>
          ) : null}
        </div>
        <p className="plugin-panel__error-banner" data-schema-error="">
          {validationError ?? copy[fileProblem]}
        </p>
      </section>
    );
  }

  const properties = entry?.schema?.properties as Record<string, SchemaField> | undefined;
  if (!entry || !properties) return null;
  const entries = Object.entries(properties);
  if (entries.length === 0) return null;

  const busy = savingKey !== null || resetting;
  const values: PluginConfigValues = entry.values;
  const secrets = entry.secrets ?? {};
  const ignoredKeys = entry.ignoredKeys ?? [];
  const saveValue = (key: string, value: SchemaJson) => run(key, () => pluginConfigClient.set({ id: pluginId, values: { [key]: value } }));
  const saveSecret = (key: string, value: string | null) => run(key, () => pluginConfigClient.setSecret!({ id: pluginId, key, value }));

  return (
    <section className="plugin-panel__schema-form" data-plugin-schema-form={pluginId}>
      <div className="plugin-panel__subhead">
        <h4 className="plugin-panel__subheading">{copy.heading}</h4>
        <button className="plugin-panel__btn" type="button" disabled={busy} data-action="reset-plugin-config" onClick={() => run(null, () => pluginConfigClient.reset({ id: pluginId }))}>
          <RotateCcw size={12} strokeWidth={2.2} aria-hidden="true" />
          <span>{resetting ? copy.resettingBtn : copy.resetBtn}</span>
        </button>
      </div>

      {ignoredKeys.length > 0 ? (
        <div className="plugin-schema__ignored-banner" role="status" data-schema-ignored={ignoredKeys.join(",")}>
          <span>{ignoredCopy.message.replace("{keys}", ignoredKeys.join(", "))}</span>
          <span className="plugin-schema__ignored-fix">{ignoredCopy.fix}</span>
        </div>
      ) : null}

      {validationError ? (
        <p className="plugin-panel__error-banner" data-schema-error="">
          {validationError}
        </p>
      ) : null}

      <div className="plugin-panel__schema-list">
        {entries
          .filter(([, field]) => isFieldVisible(field, values))
          .map(([key, field]) => (
            <SchemaFieldRow
              key={key}
              id={`${baseId}-${key}`}
              fieldKey={key}
              field={field}
              value={values[key] ?? entry.defaults[key] ?? field.default}
              secretSaved={secrets[key] === true}
              disabled={busy}
              locale={locale}
              copy={copy}
              onCommit={(value) => saveValue(key, value)}
              onSecret={(value) => saveSecret(key, value)}
            />
          ))}
      </div>
    </section>
  );
}
