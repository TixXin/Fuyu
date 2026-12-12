import { MessageCircle } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { useUnsupportedFeatures } from "../../lib/platform";
import { useMailEnabled } from "./plugin/useSourceSwitches";
import { useMessageControllers } from "./settingsControllers";

export function MessagesNoticeSource({ settings, onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.messages;
  const unsupported = useUnsupportedFeatures();
  const controllers = useMessageControllers();
  const mail = useMailEnabled(settings.mailEnabled);
  const count = [
    mail,
    !unsupported.has("qq") && controllers?.qqNotifications.snapshot.enabled,
    !unsupported.has("wechat") && controllers?.wechatReminders.snapshot.enabled,
    ...Object.values(controllers?.imSources.snapshots ?? {}).map((source) => source.enabled),
  ].filter(Boolean).length;
  return (
    <NoticeSourceRow
      source="messages"
      icon={MessageCircle}
      name={text.name}
      hint={text.hint}
      island={count > 0 ? text.island(count) : ""}
      onOpen={() => onShowPage("messagesIm")}
    />
  );
}
