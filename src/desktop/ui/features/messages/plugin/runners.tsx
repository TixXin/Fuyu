import { useMemo } from "react";
import { useUnsupportedFeatures } from "../../../lib/platform";
import type { IslandSettings } from "../../../lib/settings/types";
import type { IslandHost } from "../../plugin-kernel/islandHost";
import { defineSlot } from "../../plugin-kernel/slots";
import { useChatUnread } from "../feed/useChatUnread";
import { IM_SOURCE_IDS } from "../im-sources/imSourcesState";
import { barIconsOnly } from "../island/messageBarIcons.ts";
import { useArrivalsHeading } from "../island/useArrivalsHeading";
import { useBarIcons } from "../island/useBarIcons";
import { useIslandBanner } from "../island/useIslandBanner";
import { useIslandMessagePanel } from "../island/useIslandMessagePanel";
import { useIslandNotices } from "../island/useIslandNotices";
import { useSourceFallback } from "../island/useMessageSwitches";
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
  onTaskbar?: boolean;
  host: IslandHost;
  openIslandPage: (page: "qq") => void;
  openSettings?: (section?: "messages" | "mail") => void;
  collapseIsland: () => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function MessagesRunner({ settings, mode, page, isTucked, quiet, onTaskbar = false, host, openIslandPage, collapseIsland }: RunnerProps) {
  const unsupported = useUnsupportedFeatures();
  const notices = useIslandNotices({ mode, isTucked, quiet, revealOnMessage: settings.revealOnMessage });
  const { qqNotifications, wechatReminders, qqMail, pluginNotifications, imSources, hasMessagePreview } = notices;
  const { messageSource, setMessageSource, openMessages } = useMessageView(qqMail.closeReader, openIslandPage);
  useMessageSample(pluginNotifications.post);
  const banner = useIslandBanner({
    messageNotice: settings.messageNotice,
    islandMotion: settings.islandMotion,
    islandBounce: settings.islandBounce,
    islandMotionSpeed: settings.islandMotionSpeed,
    notices,
    mode,
    isTucked,
    quiet,
    onOpenMessages: openMessages,
    host,
  });
  const panel = useIslandMessagePanel({
    enabled: settings.messageNotice !== "line" && !quiet,
    mediaOnly: settings.messageNotice === "banner",
    durationMs: settings.messagePanelSeconds * 1000,
    notices, mode, page, openIslandPage, collapseIsland, onOpenMessages: openMessages, host,
  });
  const mailOn = useMailEnabled(settings.mailEnabled);
  useSourceReconcile(settings.mailEnabled);
  const qq = qqNotifications.snapshot.enabled && !unsupported.has("qq");
  const wechat = wechatReminders.snapshot.enabled && !unsupported.has("wechat");
  const unread = useChatUnread({ qq: qq ? qqNotifications.snapshot : null, wechat: wechat ? wechatReminders.snapshot : null, im: imSources.snapshots });
  const hold = useTuckHold({ ...settings, mailEnabled: mailOn }, { messagesOpen: mode === "expanded" && page === "qq", notices, unread });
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
  useSourceFallback(messageSource, enabledSources, setMessageSource);
  useBuiltinSourcesSync({ qqNotifications, wechatReminders, qqMail, imSources, enabledSources });
  const { banner: shown, phase, motion, instance, shellStyle, bannerRef, open, close, runAction, finishEnter, finishClose } = banner;
  const barPreview = useHeldPreview(banner.barPreview, mode === "collapsed" && !isTucked && !quiet, host);
  const barIcons = useBarIcons(barPreview);
  const grow = useSummaryGrow();
  const arrivalsHeading = useArrivalsHeading(panel.arrivals);
  const bannerView = useMemo(
    () => shown && {
      banner: shown,
      phase: phase ?? "open",
      motion,
      instance,
      bannerRef,
      onOpen: open,
      onClose: close,
      onAction: runAction,
      onEnterEnd: finishEnter,
      onCloseEnd: finishClose,
    },
    [shown, phase, motion, instance, bannerRef, open, close, runAction, finishEnter, finishClose],
  );
  useMessagesIsland({
    qq: qqNotifications,
    wechat: wechatReminders,
    mail: qqMail,
    plugin: pluginNotifications,
    im: imSources,
    enabledSources,
    unread,
    preview: barPreview,
    barIcons,
    source: messageSource,
    open: openMessages,
    panel,
    banner: bannerView,
  }, {
    showsMessage: hasMessagePreview || banner.showing || barPreview !== null,
    iconsOnly: barIconsOnly(settings.messageBarContent, onTaskbar),
    grow,
    hold,
    arrivalsHeight: panel.arrivals ? panel.height : null,
    arrivalsHeading,
    maxPanelHeight: settings.maxPanelHeight,
    pages: { qq: qq || anyImEnabled, wechat },
    bannerShellStyle: shellStyle,
  });
  return null;
}

runnerSlot.add({ id: "messages.runner", component: MessagesRunner }, OWNER);
