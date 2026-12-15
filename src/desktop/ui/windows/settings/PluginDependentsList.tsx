import { useTranslation } from "../../i18n";
import type { DependentPlugin, PluginDependents } from "./pluginDependents";
import "./PluginDetailModal.css";

function DependentItems({ items, showOffTag }: { items: readonly DependentPlugin[]; showOffTag: boolean }) {
  const text = useTranslation().settings.pluginHost.page.detail.dependents;
  return (
    <ul className="plugin-dependents__list">
      {items.map((item) => (
        <li key={item.id} className="plugin-dependents__item" data-dependent-id={item.id}>
          <span className="plugin-dependents__name">{item.title}</span>
          {item.title !== item.id ? <span className="plugin-dependents__meta">{item.id}</span> : null}
          {showOffTag && !item.enabled ? <span className="plugin-badge">{text.offTag}</span> : null}
        </li>
      ))}
    </ul>
  );
}

export function PluginDependentsList({ dependents, mode }: {
  dependents: PluginDependents;
  mode: "disable" | "uninstall";
}) {
  const text = useTranslation().settings.pluginHost.page.detail.dependents;
  if (dependents.required.length === 0 && dependents.enhanced.length === 0) return null;
  const showOffTag = mode === "uninstall";
  return (
    <div className="plugin-dependents" data-dependents-list={mode}>
      {dependents.required.length > 0 ? (
        <div className="plugin-dependents__group" data-dependents-required>
          <p className="plugin-dependents__heading">
            {mode === "disable" ? text.requiredOnDisable : text.requiredOnUninstall}
          </p>
          <DependentItems items={dependents.required} showOffTag={showOffTag} />
        </div>
      ) : null}
      {dependents.enhanced.length > 0 ? (
        <div className="plugin-dependents__group" data-dependents-enhanced>
          <p className="plugin-dependents__heading">
            {mode === "disable" ? text.enhancedOnDisable : text.enhancedOnUninstall}
          </p>
          <DependentItems items={dependents.enhanced} showOffTag={showOffTag} />
        </div>
      ) : null}
    </div>
  );
}
