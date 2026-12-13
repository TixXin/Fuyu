import { useState } from "react";
import { Repeat } from "lucide-react";
import type { ServiceEntry } from "@fuyu/plugin-base/services";
import { setBuiltinPluginEnabled, type BuiltinPlugin } from "../../features/plugin-kernel/api";
import { useErrorText, useTranslation } from "../../i18n";
import type { InstalledEntry } from "./pluginEntries";
import { marketClient, restartPlugin } from "./pluginMarketActions";
import { buildServiceTakeoverRows, planTakeoverSwitch, type ServiceTakeoverRow } from "./pluginServiceTakeover";
import type { PluginStatus } from "./usePluginHostStatus";
import "./PluginServiceTakeoverSection.css";

export function PluginServiceTakeoverSection({
  plugins,
  services,
  entries,
  builtins,
  stale,
  onOpenPlugin,
}: {
  plugins: readonly PluginStatus[] | null | undefined;
  services: readonly ServiceEntry[] | null | undefined;
  entries: readonly InstalledEntry[];
  builtins: readonly BuiltinPlugin[] | null | undefined;
  stale: boolean;
  onOpenPlugin: (id: string) => void;
}) {
  const hostText = useTranslation().settings.pluginHost;
  const text = hostText.page.takeover;
  const errorText = useErrorText();
  const [busyService, setBusyService] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const rows = buildServiceTakeoverRows({ plugins, services, entries, builtins });
  if (rows.length === 0) return null;

  const builtinTitle = (id: string | null) => {
    if (!id) return text.builtinFallback;
    return (hostText.builtinNames as Record<string, string | undefined>)[id] ?? id;
  };

  const activeSummary = (row: ServiceTakeoverRow) => {
    if (row.activeKind === "plugin") {
      const active = row.candidates.find((item) => item.id === row.activeProviderId);
      return text.activePlugin(active?.title ?? row.activeProviderId ?? "");
    }
    if (row.activeKind === "builtin") return text.activeBuiltin(builtinTitle(row.builtinId));
    return text.activeNone;
  };

  const applySwitch = async (row: ServiceTakeoverRow, target: "builtin" | string) => {
    const plan = planTakeoverSwitch(row, target);
    if (plan.disable.length === 0 && !plan.enable && !plan.enableBuiltin) return;
    setBusyService(row.service);
    setError(null);
    try {
      for (const id of plan.disable) {
        await marketClient.setEnabled({ id, enabled: false });
      }
      if (plan.enableBuiltin) {
        await setBuiltinPluginEnabled(plan.enableBuiltin, true);
      }
      if (plan.enable) {
        if (plan.restart) await restartPlugin(plan.enable);
        else await marketClient.setEnabled({ id: plan.enable, enabled: true });
      }
    } catch (failure: unknown) {
      setError(errorText(failure));
    } finally {
      setBusyService(null);
    }
  };

  return (
    <section className="plugin-takeover" data-service-takeover>
      <h3 className="plugin-page__heading">
        <span>{text.title}</span>
        <span className="plugin-page__heading-meta">{text.meta(rows.length)}</span>
      </h3>
      {error ? <p className="plugin-callout plugin-callout--bad" role="alert">{error}</p> : null}
      <ul className="plugin-takeover__list">
        {rows.map((row) => {
          const busy = busyService === row.service;
          const anyManagedEnabled = row.candidates.some((item) => item.enabled && item.managed);
          const canRestoreBuiltin = !stale && !busy && (anyManagedEnabled || (row.builtinId !== null && !row.builtinEnabled));
          return (
            <li key={row.service} className="plugin-takeover__item" data-takeover-service={row.service}>
              <div className="plugin-takeover__head">
                <div className="plugin-takeover__service">
                  <Repeat size={13} strokeWidth={2.2} aria-hidden="true" />
                  <code>{row.service}</code>
                  {row.hasConflict ? <span className="plugin-takeover__conflict" data-takeover-conflict>{text.conflict}</span> : null}
                </div>
                <span className={`plugin-takeover__active${row.activeKind === "plugin" ? " plugin-takeover__active--plugin" : ""}`}>
                  {activeSummary(row)}
                </span>
              </div>
              <div className="plugin-takeover__candidates">
                {row.candidates.map((candidate) => {
                  const canSelect = !stale && !busy && candidate.managed && !candidate.restricted && !candidate.active;
                  return (
                    <div
                      key={candidate.id}
                      className={`plugin-takeover__row${candidate.active ? " plugin-takeover__row--active" : ""}`}
                      data-takeover-candidate={candidate.id}
                    >
                      <div className="plugin-takeover__who">
                        <button className="plugin-takeover__name" type="button" onClick={() => onOpenPlugin(candidate.id)}>
                          {candidate.title}
                        </button>
                        {candidate.active ? (
                          <span className="plugin-takeover__badge plugin-takeover__badge--ok">{text.inUse}</span>
                        ) : candidate.restricted ? (
                          <span className="plugin-takeover__badge plugin-takeover__badge--warn">{text.restricted}</span>
                        ) : !candidate.enabled ? (
                          <span className="plugin-takeover__badge">{text.disabled}</span>
                        ) : !candidate.managed ? (
                          <span className="plugin-takeover__badge">{text.unmanaged}</span>
                        ) : null}
                      </div>
                      {candidate.active ? null : (
                        <button
                          className="plugin-btn plugin-btn--sm"
                          type="button"
                          data-action="takeover-use"
                          disabled={!canSelect}
                          onClick={() => void applySwitch(row, candidate.id)}
                        >
                          {busy ? text.switching : text.use}
                        </button>
                      )}
                    </div>
                  );
                })}
                <div
                  className={`plugin-takeover__row${row.activeKind === "builtin" ? " plugin-takeover__row--active" : ""}`}
                  data-takeover-candidate="builtin"
                >
                  <div className="plugin-takeover__who">
                    <span className="plugin-takeover__builtin">{text.builtinLabel(builtinTitle(row.builtinId))}</span>
                    {row.activeKind === "builtin" ? <span className="plugin-takeover__badge plugin-takeover__badge--ok">{text.inUse}</span> : null}
                  </div>
                  {row.activeKind === "builtin" && !anyManagedEnabled ? null : (
                    <button
                      className="plugin-btn plugin-btn--sm"
                      type="button"
                      data-action="takeover-restore"
                      disabled={!canRestoreBuiltin}
                      onClick={() => void applySwitch(row, "builtin")}
                    >
                      {busy ? text.switching : text.restoreBuiltin}
                    </button>
                  )}
                </div>
              </div>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
