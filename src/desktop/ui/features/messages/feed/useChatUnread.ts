import { useMemo } from "react";
import type { ImSourcesController } from "../im-sources/useImSources";
import type { QQNotificationsController } from "../qq-notifications/QQNotifications";
import type { WeChatRemindersController } from "../wechat/WeChatReminders";
import { chatUnread, type ChatUnread } from "./chatUnread.ts";
import { useFeedHandled } from "./useFeedHandled";

export function useChatUnread({ qq, wechat, im }: {
  qq: QQNotificationsController["snapshot"] | null;
  wechat: WeChatRemindersController["snapshot"] | null;
  im: ImSourcesController["snapshots"] | null;
}): ChatUnread {
  const { handled } = useFeedHandled();
  return useMemo(() => chatUnread({
    qq: qq ?? { enabled: false, items: [] },
    wechat: wechat ?? { enabled: false, items: [], pending: false, lastAttentionAt: null },
    im,
    handled: new Set(handled),
  }), [qq, wechat, im, handled]);
}
