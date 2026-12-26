import type { ComponentProps } from "react";
import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { MessageBanner } from "../banner/MessageBanner";
import type { ChatUnread } from "../feed/chatUnread.ts";
import type { ImSourcesController } from "../im-sources/useImSources";
import type { BarIcon } from "../island/messageBarIcons.ts";
import type { useIslandMessagePanel } from "../island/useIslandMessagePanel";
import type { PluginNotificationsController } from "../island/usePluginNotifications";
import type { MailController } from "../mail/MailPanel";
import type { MessageView } from "../Messages";
import type { MessagePreview, MessageSource } from "../messagePreview";
import type { QQNotificationsController } from "../qq-notifications/QQNotifications";
import type { WeChatRemindersController } from "../wechat/WeChatReminders";

export type MessagesIsland = {
  qq: QQNotificationsController;
  wechat: WeChatRemindersController;
  mail: MailController;
  plugin: PluginNotificationsController;
  im?: ImSourcesController;
  enabledSources?: Readonly<Record<MessageSource, boolean>>;
  unread: ChatUnread;
  preview: MessagePreview | null;
  barIcons?: readonly BarIcon[];
  source: MessageView;
  open: (source: MessageSource) => void;
  panel: ReturnType<typeof useIslandMessagePanel> | null;
  banner: ComponentProps<typeof MessageBanner> | null;
};

export const messagesIsland = createRunnerStore<MessagesIsland | null>(null);
