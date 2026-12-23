import { useState } from "react";
import type { IslandSettings } from "../../../lib/settings/types";
import { otherChatUnread, type ChatUnread } from "../feed/chatUnread.ts";
import { hasNewUnreadMail, hasUnreadMessages, holdsTuck, mailSeen, nextMailBaselines, sameBaselines, type MailBaselines } from "./tuckHold";
import type { useIslandNotices } from "./useIslandNotices";

type Notices = Pick<ReturnType<typeof useIslandNotices>, "wechatReminders" | "qqMail" | "preview">;

export function useTuckHold(settings: IslandSettings, { messagesOpen, notices, unread }: {
  messagesOpen: boolean;
  notices: Notices;
  unread: ChatUnread;
}): boolean {
  const { wechatReminders: wechat, qqMail: mail, preview } = notices;
  const [mailBaselines, setMailBaselines] = useState<MailBaselines>({});
  const baselines = nextMailBaselines(mailBaselines, mail.mailboxes, mailSeen({ messagesOpen, previewSource: preview?.source ?? null }));
  if (!sameBaselines(baselines, mailBaselines)) setMailBaselines(baselines);
  const messagesUnread = hasUnreadMessages({
    qq: { enabled: true, count: unread.counts.qq ?? 0 },
    wechat: { enabled: wechat.snapshot.enabled, pending: wechat.snapshot.pending && Boolean(unread.counts.wechat) },
    mail: { enabled: settings.mailEnabled, newUnread: hasNewUnreadMail(baselines, mail.mailboxes) },
    im: { unread: otherChatUnread(unread.counts).count },
  });
  return holdsTuck(settings, { todoInProgress: false, agentWaiting: false, musicPlaying: false, messagesUnread });
}
