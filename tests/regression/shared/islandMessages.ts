import type { ComponentProps } from "react";
import type { BannerShellStyle } from "../../../src/desktop/ui/lib/theme/bannerMotion";
import type { MessageBanner } from "../../../src/desktop/ui/features/messages/banner/MessageBanner";
import { useChatUnread } from "../../../src/desktop/ui/features/messages/feed/useChatUnread";
import type { ImSourcesController } from "../../../src/desktop/ui/features/messages/im-sources/useImSources";
import type { useIslandMessagePanel } from "../../../src/desktop/ui/features/messages/island/useIslandMessagePanel";
import type { MailController } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import type { MessagePreview, MessageSource } from "../../../src/desktop/ui/features/messages/messagePreview";
import { useSummaryGrow } from "../../../src/desktop/ui/features/messages/island/useSummaryFit";
import { useMessagesIsland } from "../../../src/desktop/ui/features/messages/plugin/islandMessages";
import type { QQNotificationsController } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import type { WeChatRemindersController } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";

export type FixtureMessages = {
  qq: QQNotificationsController;
  wechat: WeChatRemindersController;
  mail: MailController;
  plugin?: PluginNotificationsController;
  im?: ImSourcesController;
  preview?: MessagePreview | null;
  open?: (source: MessageSource) => void;
  panel?: ReturnType<typeof useIslandMessagePanel> | null;
  banner?: ComponentProps<typeof MessageBanner> | null;
  bannerShellStyle?: BannerShellStyle | null;
};

export const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
const ignoreOpen = () => {};
const FLAGS = { showsMessage: false, hold: false, arrivalsHeight: null, maxPanelHeight: 490 };
const NO_PAGES = { qq: false, wechat: false };

export function useFixtureMessages(messages: FixtureMessages | null) {
  const unread = useChatUnread({ qq: messages?.qq.snapshot ?? null, wechat: messages?.wechat.snapshot ?? null, im: messages?.im?.snapshots ?? null });
  const state = messages && {
    qq: messages.qq,
    wechat: messages.wechat,
    mail: messages.mail,
    plugin: messages.plugin ?? NO_PLUGIN_NOTIFICATIONS,
    im: messages.im,
    unread,
    preview: messages.preview ?? null,
    source: "qq" as const,
    open: messages.open ?? ignoreOpen,
    panel: messages.panel ?? null,
    banner: messages.banner ?? null,
  };
  const grow = useSummaryGrow();
  useMessagesIsland(state, {
    ...FLAGS,
    grow,
    bannerShellStyle: messages?.bannerShellStyle ?? null,
    pages: messages ? { qq: messages.qq.snapshot.enabled, wechat: messages.wechat.snapshot.enabled } : NO_PAGES,
  });
}
