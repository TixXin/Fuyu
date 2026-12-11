import { useState } from "react";
import { Check, FileUp, FolderSync, Layers, SkipForward, type LucideIcon } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { openProfileFile, pickProfileFile } from "../../lib/profile/api.ts";
import { bundleText, type RecommendedBundle } from "../../lib/onboarding-bundle/recommend";
import type { MarketFocusTarget, SettingsFocusSection } from "../settings/storage";
import "./OriginPicker.css";

type Origin = "sync" | "profile" | "bundles" | "skip";

export function OriginPicker({
  bundles,
  onLeaveForSettings,
}: {
  bundles: readonly RecommendedBundle[];
  onLeaveForSettings: (section?: SettingsFocusSection, market?: MarketFocusTarget) => void;
}) {
  const t = useTranslation();
  const text = t.onboarding.origin;
  const { locale } = useLocale();
  const [origin, setOrigin] = useState<Origin | null>(null);
  const [picked, setPicked] = useState<readonly string[]>([]);
  const [profileError, setProfileError] = useState<string | null>(null);
  const errorText = useErrorText();
  const chosen = picked.filter((id) => bundles.some((bundle) => bundle.id === id));
  const options: { id: Origin; icon: LucideIcon; label: string; desc: string }[] = [
    { id: "sync", icon: FolderSync, ...text.sync },
    { id: "profile", icon: FileUp, ...text.profile },
    ...(bundles.length > 0 ? [{ id: "bundles" as const, icon: Layers, ...text.bundles }] : []),
    { id: "skip", icon: SkipForward, ...text.skip },
  ];
  const importProfile = () => {
    setProfileError(null);
    void pickProfileFile(text.profile.pickTitle)
      .then(async (path) => {
        if (!path) return;
        await openProfileFile(path);
        onLeaveForSettings("general");
      })
      .catch((error: unknown) => setProfileError(errorText(error)));
  };
  const toggle = (id: string) => setPicked((current) => (current.includes(id) ? current.filter((other) => other !== id) : [...current, id]));

  return (
    <section className="release-act__section origin-picker" aria-label={text.title} data-origin={origin ?? "none"}>
      <div className="release-act__section-head">
        <h2 className="release-act__section-title">{text.title}</h2>
        <span className="release-act__section-hint">{text.hint}</span>
      </div>
      <div className="origin-picker__options">
        {options.map(({ id, icon: Icon, label, desc }) => (
          <button key={id} type="button" className="release-act__card origin-picker__option" aria-pressed={origin === id} data-origin-option={id} onClick={() => setOrigin(id)}>
            <span className="release-act__card-icon" aria-hidden="true">
              <Icon size={16} />
            </span>
            <span className="release-act__card-body">
              <span className="release-act__card-title">{label}</span>
              <span className="release-act__card-desc">{desc}</span>
            </span>
          </button>
        ))}
      </div>
      {origin === "sync" && (
        <div className="origin-picker__panel">
          <button type="button" className="onboarding__button" data-action="onboarding-sync-open" onClick={() => onLeaveForSettings("sync")}>
            {text.sync.action}
          </button>
        </div>
      )}
      {origin === "profile" && (
        <div className="origin-picker__panel">
          <span className="release-act__card-desc">{text.profile.note}</span>
          <button type="button" className="onboarding__button onboarding__button--primary" data-action="onboarding-profile-open" onClick={importProfile}>
            {text.profile.action}
          </button>
          {profileError && <span className="origin-picker__error" role="alert">{profileError}</span>}
        </div>
      )}
      {origin === "bundles" && bundles.length > 0 && (
        <div className="origin-picker__panel">
          <span className="release-act__section-hint">{text.bundles.pickHint}</span>
          <div className="origin-picker__bundles">
            {bundles.map((bundle) => {
              const on = chosen.includes(bundle.id);
              const desc = bundleText(bundle.description, locale);
              return (
                <button key={bundle.id} type="button" className="origin-picker__bundle" aria-pressed={on} data-onboarding-bundle={bundle.id} onClick={() => toggle(bundle.id)}>
                  <span className="origin-picker__bundle-top">
                    <span className="origin-picker__tick" aria-hidden="true">{on && <Check size={12} strokeWidth={2.6} />}</span>
                    <span className="release-act__card-body">
                      <span className="release-act__card-title">{bundleText(bundle.displayName, locale)}</span>
                      {desc && <span className="release-act__card-desc">{desc}</span>}
                    </span>
                  </span>
                  <span className="release-act__members origin-picker__members" aria-label={t.onboarding.bundle.contains}>
                    {bundle.members.map((member) => (
                      <span key={member.name} className="release-act__member">
                        {bundleText(member.displayName, locale)}
                      </span>
                    ))}
                  </span>
                </button>
              );
            })}
          </div>
          <div className="origin-picker__install">
            <span className="release-act__card-desc">{text.bundles.note}</span>
            <button
              type="button"
              className="onboarding__button onboarding__button--primary"
              data-action="onboarding-bundle-open"
              disabled={chosen.length === 0}
              onClick={() => onLeaveForSettings("pluginMarket", { bundle: chosen[0], bundles: chosen })}
            >
              {chosen.length === 0 ? text.bundles.pickFirst : text.bundles.install(chosen.length)}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
