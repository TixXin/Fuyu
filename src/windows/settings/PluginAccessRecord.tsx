import { useEffect, useState } from "react";
import { useLocale, useTranslation } from "../../i18n";
import { ACCESS_KINDS, type AccessEntry, type AccessKind, type PluginAccess } from "./pluginAccess";

export type AccessReader = (plugin: string) => Promise<PluginAccess>;

type Loaded = { plugin: string; access: PluginAccess | "failed" };

function EntryLine({ kind, entry }: { kind: AccessKind; entry: AccessEntry }) {
  const text = useTranslation().settings.pluginHost.page.detail.access;
  const { locale } = useLocale();
  const modes = kind === "files" ? entry.detail.filter((mode): mode is "read" | "write" => mode === "read" || mode === "write").map((mode) => text.modes[mode]) : [];
  const members = kind === "services" ? entry.detail : [];
  const when = new Date(entry.last).toLocaleString(locale === "en" ? "en" : "zh-CN");
  return (
    <li className="plugin-access__entry" data-access-entry={entry.name} title={`${text.times(entry.count)} · ${when}`}>
      <code className="plugin-access__name">{entry.name}</code>
      {members.length ? <span className="plugin-access__meta">{members.join(", ")}</span> : null}
      {modes.length ? <span className="plugin-access__meta">{modes.join(" / ")}</span> : null}
      {entry.folded ? <span className="plugin-access__meta">{text.folder}</span> : null}
      {entry.undeclared ? <span className="plugin-badge plugin-badge--warn" data-access-undeclared>{text.undeclared}</span> : null}
      {entry.fresh ? <span className="plugin-badge plugin-badge--new" data-access-fresh>{text.fresh}</span> : null}
    </li>
  );
}

export function PluginAccessRecord({ plugin, read, restricted = false }: { plugin: string; read?: AccessReader; restricted?: boolean }) {
  const text = useTranslation().settings.pluginHost.page.detail.access;
  const { locale } = useLocale();
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  useEffect(() => {
    if (!read) return;
    let live = true;
    read(plugin).then(
      (access) => live && setLoaded({ plugin, access }),
      () => live && setLoaded({ plugin, access: "failed" }),
    );
    return () => {
      live = false;
    };
  }, [plugin, read]);
  const access = loaded?.plugin === plugin ? loaded.access : null;
  const record = access && access !== "failed" ? access : null;
  const shown = record ? ACCESS_KINDS.filter((kind) => record.kinds[kind].length > 0 || !record.recording[kind]) : [];
  const empty = record ? ACCESS_KINDS.every((kind) => record.kinds[kind].length === 0) : false;
  const date = record?.since ? new Date(record.since).toLocaleDateString(locale === "en" ? "en" : "zh-CN") : "";
  let body;
  if (!read) body = <p className="plugin-callout" data-access-offline>{text.offline}</p>;
  else if (!access) body = <p className="plugin-callout">{text.loading}</p>;
  else if (access === "failed") body = <p className="plugin-callout" data-access-failed>{text.failed}</p>;
  else body = (
    <>
      {empty ? <p className="plugin-callout" data-access-empty>{text.empty}</p> : null}
      {shown.length ? (
        <div className="plugin-card plugin-access">
          {shown.map((kind) => (
            <div key={kind} className="plugin-access__group" data-access-kind={kind}>
              <span className="plugin-access__kind">{text.kinds[kind]}</span>
              {access.recording[kind] ? (
                <ul className="plugin-access__list">
                  {access.kinds[kind].map((entry) => <EntryLine key={entry.name} kind={kind} entry={entry} />)}
                </ul>
              ) : (
                <span className="plugin-access__off" data-access-not-recorded>{text.notRecorded}</span>
              )}
              {access.dropped[kind] ? <span className="plugin-access__off">{text.dropped(access.dropped[kind] ?? 0)}</span> : null}
            </div>
          ))}
        </div>
      ) : null}
    </>
  );
  return (
    <section className="plugin-access-record" data-access-record>
      <h3 className="plugin-page__heading">
        {text.heading}
        {record?.version ? <span className="plugin-page__heading-meta">{text.since(record.version, date)}</span> : null}
      </h3>
      {body}
      {restricted ? <p className="plugin-callout" data-access-blocked>{text.blocked}</p> : null}
      <p className="plugin-foot">
        {text.note}
        {record?.previousVersion ? ` ${text.freshSince(record.previousVersion)}` : ""}
      </p>
    </section>
  );
}
