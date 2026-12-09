import { useState, type Dispatch, type SetStateAction } from "react";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { useFlash } from "../../components/settings/useFlash";
import { useTranslation } from "../../i18n";
import {
  applyCustomProfile,
  duplicateCustomProfile,
  MAX_CUSTOM_PROFILES,
  removeCustomProfile,
  saveCurrentCustomProfile,
  toggleCustomProfile,
} from "../../lib/ai-services/profiles";
import type { TranslationSettings } from "../../lib/ai-services/storage";

export function AiCustomProfilesRow({
  settings,
  setSettings,
  onApplied,
}: {
  settings: TranslationSettings;
  setSettings: Dispatch<SetStateAction<TranslationSettings>>;
  onApplied: () => void;
}) {
  const text = useTranslation().translator.customProfiles;
  const [nameDraft, setNameDraft] = useState("");
  const [notice, flash] = useFlash<string>();
  const canSave =
    settings.provider === "custom"
    && settings.customProfiles.length < MAX_CUSTOM_PROFILES
    && Boolean(settings.customBaseUrl.trim() || settings.models.custom?.trim());

  if (settings.provider !== "custom" && settings.customProfiles.length === 0) {
    return null;
  }

  return (
    <SettingsRow
      since="off"
      title={text.title}
      hint={text.hint}
      description={notice ? <span role="status">{notice}</span> : undefined}
    >
      <div className="ai-profiles">
        {settings.provider === "custom" && (
          <div className="ai-profiles__save">
            <SettingsInput
              aria-label={text.namePlaceholder}
              placeholder={text.namePlaceholder}
              value={nameDraft}
              onChange={(event) => setNameDraft(event.currentTarget.value)}
            />
            <SettingsLinkButton
              disabled={!canSave}
              onClick={() => {
                setSettings((current) => saveCurrentCustomProfile(current, nameDraft, text.fallbackName));
                setNameDraft("");
                flash(text.saved);
              }}
            >
              {text.saveCurrent}
            </SettingsLinkButton>
          </div>
        )}
        {settings.customProfiles.length === 0 ? (
          <p className="ai-profiles__empty">{text.empty}</p>
        ) : (
          <ul className="ai-profiles__list">
            {settings.customProfiles.map((profile) => {
              const isActive = settings.provider === "custom" && settings.activeCustomProfileId === profile.id;
              const summary = [profile.baseUrl, profile.model].filter(Boolean).join(" · ");
              return (
                <li
                  key={profile.id}
                  className={`ai-profiles__item${isActive ? " ai-profiles__item--active" : ""}${profile.enabled ? "" : " ai-profiles__item--disabled"}`}
                  data-ai-profile={profile.id}
                >
                  <div className="ai-profiles__meta">
                    <span className="ai-profiles__name-row">
                      <span className="ai-profiles__name">{profile.name}</span>
                      {isActive && <span className="ai-profiles__badge">{text.active}</span>}
                    </span>
                    {summary && <span className="ai-profiles__summary">{summary}</span>}
                  </div>
                  <div className="ai-profiles__actions">
                    <SettingsSwitch
                      id={`ai-profile-toggle-${profile.id}`}
                      checked={profile.enabled}
                      ariaLabel={text.toggleLabel(profile.name)}
                      onChange={(enabled) => {
                        setSettings((current) => toggleCustomProfile(current, profile.id, enabled));
                        onApplied();
                      }}
                    />
                    <SettingsLinkButton
                      disabled={!profile.enabled || isActive}
                      onClick={() => {
                        setSettings((current) => applyCustomProfile(current, profile.id));
                        onApplied();
                      }}
                    >
                      {text.use}
                    </SettingsLinkButton>
                    <SettingsLinkButton
                      disabled={settings.customProfiles.length >= MAX_CUSTOM_PROFILES}
                      onClick={() => {
                        setSettings((current) => duplicateCustomProfile(current, profile.id, text.copySuffix));
                        onApplied();
                        flash(text.duplicated);
                      }}
                    >
                      {text.duplicate}
                    </SettingsLinkButton>
                    <SettingsLinkButton
                      tone="danger"
                      onClick={() => setSettings((current) => removeCustomProfile(current, profile.id))}
                    >
                      {text.remove}
                    </SettingsLinkButton>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </SettingsRow>
  );
}
