import type { ComponentType } from "react";
import { useTranslation } from "../../i18n";
import { SettingsInfoHint } from "./SettingsInfoHint";
import "./FeatureHeader.css";

export type HeaderFeature = "todos" | "calendar" | "music" | "translation" | "clipboard" | "shelf" | "screenshot" | "voiceInput" | "agents" | "generalSync";

export function FeatureHeader({ feature, icon: Icon }: {
  feature: HeaderFeature;
  icon: ComponentType<{ size?: number | string; strokeWidth?: number | string }>;
}) {
  const settings = useTranslation().settings;
  const name = feature === "agents" ? settings.categories.entries.agents : settings.categories[feature];
  const hint = feature === "generalSync" ? settings.pluginHost.builtinSummaries.sync : settings.overview.features[feature];

  return (
    <section className="settings-group">
      <div className="feature-header">
        <div className="settings-row feature-header__row" data-search="off">
          <span className="feature-header__icon" aria-hidden="true"><Icon size={22} strokeWidth={1.8} /></span>
          <div className="feature-header__text">
            <strong className="feature-header__name">
              {name}
              <SettingsInfoHint content={hint} />
            </strong>
          </div>
        </div>
      </div>
    </section>
  );
}
