import { useEffect, useState, type ReactNode } from "react";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import "../../../components/settings/SettingsInput.css";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { MessageSourceIcon } from "../MessageSourceIcon";
import type { ImSourceId } from "../im-sources/imSourcesState";
import type { ImSourcesController } from "../im-sources/useImSources";
import type { QQNotificationsController } from "../qq-notifications/QQNotifications";
import type { WeChatRemindersController } from "../wechat/WeChatReminders";
import { formatWatchContacts, parseWatchContacts } from "../wechat/watchFilter";
import { MessageSourceRow } from "./MessageSourceRow";
import { chatCapability, chatTone, needsAccess, type ChatSource, type ChatSourceState } from "./sourceRows.ts";

function ChatRow({ source, state, statusText, exposeUi = false, installed = false, busy, extra, onToggle, onGrant, onOpenSettings }: {
  source: ChatSource;
  state: ChatSourceState;
  statusText: string;
  exposeUi?: boolean;
  installed?: boolean;
  busy: boolean;
  extra?: ReactNode;
  onToggle: (enabled: boolean) => void;
  onGrant?: () => void;
  onOpenSettings?: () => void;
}) {
  const t = useTranslation();
  const labels = t.settings.messageSources;
  const tone = chatTone(state, isMacOS);
  const access = needsAccess(state);
  const asks = state.status === "permissionRequired";
  const act = asks ? onGrant : onOpenSettings;

  return (
    <MessageSourceRow
      kind={source}
      icon={<MessageSourceIcon source={source} size={20} />}
      name={t.messages.sourceLabels[source]}
      enabled={state.enabled}
      tone={tone}
      status={state.error || (access && isMacOS ? labels.waitingForAccessMac : statusText)}
      capability={tone === "ok" || tone === "off" ? labels.capability[chatCapability(source, { mac: isMacOS, wechatExposeUi: exposeUi })] : undefined}
      extra={tone === "ok" || tone === "off" ? extra : undefined}
      badge={installed && !state.enabled ? <span className="messages-settings__installed">{labels.installedBadge}</span> : undefined}
      action={access && !isMacOS && act ? <SettingsLinkButton disabled={busy} onClick={act}>{asks ? t.qq.grant : t.qq.settings}</SettingsLinkButton> : undefined}
      disabled={busy}
      onToggle={onToggle}
    />
  );
}

export function QQSourceRows({ controller }: { controller: QQNotificationsController }) {
  const t = useTranslation();
  const { snapshot, busy, actionError, setEnabled, requestAccess, openSettings } = controller;

  return (
    <ChatRow
      source="qq"
      state={{ enabled: snapshot.enabled, status: snapshot.status, error: actionError || snapshot.error }}
      statusText={t.qq.status[snapshot.status]}
      busy={busy}
      onToggle={(enabled) => void setEnabled(enabled)}
      onGrant={() => void requestAccess()}
      onOpenSettings={() => void openSettings()}
    />
  );
}

export function WeChatSourceRows({ controller }: { controller: WeChatRemindersController }) {
  const t = useTranslation();
  const { snapshot, watchContacts, watchAllowMentions, busy, actionError, setEnabled, setExposeUi, setHideTaskbarButton, setWatchFilter } = controller;
  const options = snapshot.enabled && !isMacOS;
  const formattedContacts = formatWatchContacts(watchContacts);
  const [draftContacts, setDraftContacts] = useState(formattedContacts);
  useEffect(() => setDraftContacts(formattedContacts), [formattedContacts]);

  const commitWatchContacts = () => {
    const parsed = parseWatchContacts(draftContacts);
    const nextText = formatWatchContacts(parsed);
    setDraftContacts(nextText);
    if (nextText !== formattedContacts) {
      void setWatchFilter(parsed, watchAllowMentions);
    }
  };

  return (
    <>
      <ChatRow
        source="wechat"
        state={{ enabled: snapshot.enabled, status: snapshot.status, error: actionError || snapshot.error }}
        statusText={t.wechat.status[snapshot.status]}
        exposeUi={snapshot.exposeUi}
        busy={busy}
        onToggle={(enabled) => void setEnabled(enabled)}
      />
      {options && (
        <SettingsToggleRow
          title={t.wechat.exposeUi}
          description={<>{t.wechat.exposeUiDescription}{snapshot.exposeStatus && <><br />{snapshot.exposeStatus}</>}</>}
          checked={snapshot.exposeUi}
          indent
          onChange={(enabled) => void setExposeUi(enabled)}
        />
      )}
      {options && snapshot.exposeUi && (
        <>
          <SettingsToggleRow
            title={t.wechat.hideTaskbarButton}
            description={t.wechat.hideTaskbarButtonDescription}
            checked={snapshot.hideTaskbarButton}
            indent
            onChange={(enabled) => void setHideTaskbarButton(enabled)}
          />
          <SettingsRow
            title={t.wechat.watchContacts}
            description={t.wechat.watchContactsDescription}
            labelFor="wechat-watch-contacts"
            indent
          >
            <textarea
              id="wechat-watch-contacts"
              className="settings-input source-row__contacts"
              rows={3}
              spellCheck={false}
              value={draftContacts}
              placeholder={t.wechat.watchContactsPlaceholder}
              disabled={busy}
              onChange={(event) => setDraftContacts(event.currentTarget.value)}
              onBlur={commitWatchContacts}
            />
          </SettingsRow>
          <SettingsToggleRow
            title={t.wechat.watchAllowMentions}
            description={t.wechat.watchAllowMentionsDescription}
            checked={watchAllowMentions}
            disabled={busy || watchContacts.length === 0}
            indent
            onChange={(enabled) => void setWatchFilter(watchContacts, enabled)}
          />
        </>
      )}
    </>
  );
}

export function ImSourceRows({ source, imSources, onToggled }: { source: ImSourceId; imSources: ImSourcesController; onToggled?: () => void }) {
  const t = useTranslation();
  const labels = t.settings.messageSources;
  const [explained, setExplained] = useState(false);
  const snapshot = imSources.snapshots[source];
  const state = { enabled: snapshot.enabled, status: snapshot.status, error: imSources.actionErrors[source] || snapshot.error };
  const tone = chatTone(state, isMacOS);
  const explains = !isMacOS;

  return (
    <>
      <ChatRow
        source={source}
        state={state}
        statusText={t.qq.status[snapshot.status]}
        installed={snapshot.installed}
        busy={imSources.busySource === "all" || imSources.busySource === source}
        extra={explains ? (
          <button className="source-row__more" type="button" aria-expanded={explained} onClick={() => setExplained(!explained)}>{labels.howToSeeContent}</button>
        ) : undefined}
        onToggle={(enabled) => {
          onToggled?.();
          void imSources.setEnabled(source, enabled);
        }}
        onGrant={() => void imSources.requestAccess(source)}
        onOpenSettings={() => void imSources.openSettings(source)}
      />
      {explains && explained && (tone === "ok" || tone === "off") && (
        <SettingsRow searchable={false} indent title={<span className="source-row__note">{labels.imContentHint[source]}</span>} />
      )}
    </>
  );
}
