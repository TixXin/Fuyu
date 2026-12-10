import type { ComponentType, ReactNode } from "react";
import { useTranslation } from "../../i18n";
import { SettingsInfoHint } from "./SettingsInfoHint";
import "./FeatureHeader.css";

export type HeaderFeature = "todos" | "calendar" | "music" | "translation" | "clipboard" | "shelf" | "screenshot" | "voiceInput" | "agents" | "messages" | "behaviorAlerts";

export function FeatureHeader({
  feature,
  icon: Icon,
  status,
  aside,
  off = false,
}: {
  feature: HeaderFeature;
  icon: ComponentType<{ size?: number | string; strokeWidth?: number | string }>;
  status?: ReactNode;
  aside?: ReactNode;
  off?: boolean;
}) {
  const settings = useTranslation().settings;
  const name = feature === "behaviorAlerts" ? settings.categories.entries.behaviorAlerts : settings.categories[feature];

  return (
    <section className="settings-group">
      <div className={off ? "feature-header feature-header--off" : "feature-header"}>
        <div className="settings-row feature-header__row" data-search="off">
          <span className="feature-header__icon" aria-hidden="true"><Icon size={22} strokeWidth={1.8} /></span>
          <div className="feature-header__text">
            <strong className="feature-header__name">
              {name}
              <SettingsInfoHint content={settings.overview.features[feature]} />
            </strong>
            {status && !off ? <span className="feature-header__status">{status}</span> : null}
          </div>
          {aside ? <span className="feature-header__aside">{aside}</span> : null}
        </div>
      </div>
    </section>
  );
}
