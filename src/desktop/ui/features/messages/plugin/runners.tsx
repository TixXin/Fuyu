import { useMemo } from "react";
import { useTranslation } from "../../../i18n";
import type { IntegrationHealthEntry } from "../../../lib/integration-health/health";
import { useIntegrationHealthNotices } from "../../../lib/integration-health/useIntegrationHealthNotices";
import { islandNoticesV1 } from "../../../lib/island-notices/service";
import { useUnsupportedFeatures } from "../../../lib/platform";
import type { IslandSettings } from "../../../lib/settings/types";
import type { IslandHost } from "../../plugin-kernel/islandHost";
import { windowServices } from "../../plugin-kernel/services";
import { defineSlot } from "../../plugin-kernel/slots";
import { IM_SOURCE_IDS, imSourceHealth } from "../im-sources/imSourcesState";
import { mailboxHealth } from "../mail/mailAccounts";
import { useArrivalsHeading } from "../island/useArrivalsHeading";
import { useIslandBanner } from "../island/useIslandBanner";
import { useIslandMessagePanel } from "../island/useIslandMessagePanel";
import { useIslandNotices } from "../island/useIslandNotices";
import { useMailSwitch, useSourceFallback } from "../island/useMessageSwitches";
import { useMessageSample } from "../island/useMessageSample";
import { useMessageView } from "../island/useMessageView";
import { useHeldPreview } from "../island/useHeldPreview";
import { useSummaryGrow } from "../island/useSummaryFit";
import { useTuckHold } from "../island/useTuckHold";
import type { MessageSource } from "../messagePreview";
import { useMessagesIsland } from "./islandMessages";
import { OWNER } from "./owner.ts";
import { useBuiltinSourcesSync } from "./useBuiltinSourcesSync";
import { useMailEnabled, useSourceReconcile } from "./useSourceSwitches";

type RunnerProps = {
  settings: IslandSettings;
  mode: string;
  page: string;
  isTucked: boolean;
  quiet: boolean;
  host: IslandHost;
  openIslandPage: (page: "qq") => void;
  openSettings?: (section?: "messages" | "mail") => void;
  collapseIsland: () => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const islandNotices = windowServices.get(islandNoticesV1);

function MessagesRunner({ settings, mode, page, isTucked, quiet, host, openIslandPage, openSettings, collapseIsland }: RunnerProps) {
  const t = useTranslation();
  const unsupported = useUnsupportedFeatures();
  const notices = useIslandNotices({ mode, isTucked, quiet, revealOnMessage: settings.revealOnMessage });
  const { qqNotifications, wechatReminders, qqMail, pluginNotifications, imSources, hasMessagePreview } = notices;
  const { messageSource, setMessageSource, openMessages } = useMessageView(qqMail.closeReader, openIslandPage);
  useMessageSample(pluginNotifications.post);
  const banner = useIslandBanner({ messageNotice: settings.messageNotice, notices, mode, isTucked, quiet, onOpenMessages: openMessages, host });
  const panel = useIslandMessagePanel({
    enabled: settings.messageNotice !== "line" && !quiet,
    mediaOnly: settings.messageNotice === "banner",
    durationMs: settings.messagePanelSeconds * 1000,
    notices, mode, page, openIslandPage, collapseIsland, onOpenMessages: openMessages, host,
  });
  const mailOn = useMailEnabled(settings.mailEnabled);
  const mailHealthEntries = useMemo<IntegrationHealthEntry[]>(() => {
    if (!mailOn) return [];
    return qqMail.mailboxes
      .filter((mailbox): mailbox is typeof mailbox & { email: string } => Boolean(mailbox.email && mailbox.configured && mailbox.enabled))
      .map((mailbox) => ({
        sourceKey: `mail:${mailbox.email}`,
        label: mailbox.email,
        health: mailboxHealth(mailbox),
      }));
  }, [mailOn, qqMail.mailboxes]);
  useIntegrationHealthNotices({
    pluginId: OWNER,
    section: "mail",
    entries: mailHealthEntries,
    notices: islandNotices,
    onOpenSettings: () => openSettings?.("mail"),
    enabled: mailOn,
  });
  const hold = useTuckHold({ ...settings, mailEnabled: mailOn }, { messagesOpen: mode === "expanded" && page === "qq", notices });
  useSourceReconcile(settings.mailEnabled);
  useMailSwitch(mailOn, qqMail);
  const qq = qqNotifications.snapshot.enabled && !unsupported.has("qq");
  const wechat = wechatReminders.snapshot.enabled && !unsupported.has("wechat");
  const enabledSources = useMemo<Record<MessageSource, boolean>>(() => ({
    qq,
    wechat,
    qqMail: mailOn,
    telegram: imSources.snapshots.telegram.enabled,
    discord: imSources.snapshots.discord.enabled,
    whatsapp: imSources.snapshots.whatsapp.enabled,
    tim: imSources.snapshots.tim.enabled,
    feishu: imSources.snapshots.feishu.enabled,
    dingtalk: imSources.snapshots.dingtalk.enabled,
    wecom: imSources.snapshots.wecom.enabled,
    line: imSources.snapshots.line.enabled,
  }), [qq, wechat, mailOn, imSources.snapshots]);
  const anyImEnabled = IM_SOURCE_IDS.some((id) => enabledSources[id]);
  const imHealthEntries = useMemo<IntegrationHealthEntry[]>(() => {
    if (!anyImEnabled) return [];
    return IM_SOURCE_IDS
      .filter((id) => imSources.snapshots[id].enabled)
      .map((id) => ({
        sourceKey: `im:${id}`,
        label: t.messages.sourceLabels[id],
        health: imSourceHealth(imSources.snapshots[id]),
      }));
  }, [anyImEnabled, imSources.snapshots, t.messages.sourceLabels]);
  useIntegrationHealthNotices({
    pluginId: OWNER,
    section: "messages",
    entries: imHealthEntries,
    notices: islandNotices,
    onOpenSettings: () => openSettings?.("messages"),
    enabled: anyImEnabled,
  });
  useSourceFallback(messageSource, enabledSources, setMessageSource);
  useBuiltinSourcesSync({ qqNotifications, wechatReminders, qqMail, imSources, enabledSources });
  const { banner: shown, bannerRef, open, close, runAction } = banner;
  const barPreview = useHeldPreview(banner.barPreview, mode === "collapsed" && !isTucked && !quiet, host);
  const grow = useSummaryGrow();
  const arrivalsHeading = useArrivalsHeading(panel.arrivals);
  const bannerView = useMemo(() => shown && { banner: shown, bannerRef, onOpen: open, onClose: close, onAction: runAction }, [shown, bannerRef, open, close, runAction]);
  useMessagesIsland({
    qq: qqNotifications,
    wechat: wechatReminders,
    mail: qqMail,
    plugin: pluginNotifications,
    im: imSources,
    enabledSources,
    preview: barPreview,
    source: messageSource,
    open: openMessages,
    panel,
    banner: bannerView,
  }, {
    showsMessage: hasMessagePreview || banner.showing || barPreview !== null,
    grow,
    hold,
    arrivalsHeight: panel.arrivals ? panel.height : null,
    arrivalsHeading,
    maxPanelHeight: settings.maxPanelHeight,
    pages: { qq: qq || anyImEnabled, wechat },
  });
  return null;
}

runnerSlot.add({ id: "messages.runner", component: MessagesRunner }, OWNER);
