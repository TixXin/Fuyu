import { lazy, useLayoutEffect, useMemo } from "react";
import { noticeSources, settingsRunners } from "../../plugin-kernel/settingsSlots";
import { useImSources } from "../im-sources/useImSources";
import { useQQNotifications } from "../qq-notifications/QQNotifications";
import { useWeChatReminders } from "../wechat/WeChatReminders";
import { announceMessageControllers, holdMessageControllers } from "../settingsControllers";
import { NoticeCenterLinkGroup } from "../../../components/settings/NoticeCenterLinkGroup";
import { addSettingsCategory, type SettingsCategory } from "../../plugin-kernel/settingsCategories";
import type { IslandSettings } from "../../../lib/settings/types";
import type { PlatformFeature } from "../../../lib/platform";
import { MessagesNoticeSource } from "../MessagesNoticeSource";
import { OWNER } from "./owner.ts";

const MessagesSettingsPage = lazy(() => import("../MessagesSettingsPage").then((m) => ({ default: m.MessagesSettingsPage })));

type PageProps = {
  settings: IslandSettings;
  unsupported: ReadonlySet<PlatformFeature>;
  onSettingsChange(settings: IslandSettings): void;
  onShowPage(page: SettingsCategory): void;
};

function MessagesRunner() {
  const qqNotifications = useQQNotifications(false);
  const wechatReminders = useWeChatReminders(false);
  const imSources = useImSources(false);
  const controllers = useMemo(() => ({ qqNotifications, wechatReminders, imSources }), [qqNotifications, wechatReminders, imSources]);
  holdMessageControllers(controllers);
  useLayoutEffect(() => {
    holdMessageControllers(controllers);
    announceMessageControllers();
    return () => {
      holdMessageControllers(null);
      announceMessageControllers();
    };
  }, [controllers]);
  return null;
}

settingsRunners.add({ id: "messages.controllers", component: MessagesRunner }, OWNER);

const messagesPage = (tab: "messages" | "messagesIm") =>
  function MessagesPage({ settings, unsupported, onSettingsChange, onShowPage }: PageProps) {
    return (
      <>
        <MessagesSettingsPage tab={tab} settings={settings} unsupported={unsupported} onSettingsChange={onSettingsChange} />
        {tab === "messagesIm" ? <NoticeCenterLinkGroup onOpen={() => onShowPage("messages")} /> : null}
      </>
    );
  };

addSettingsCategory("messages", messagesPage("messages"), OWNER);
addSettingsCategory("messagesIm", messagesPage("messagesIm"), OWNER);
noticeSources.add({ id: "noticeCenter.messages", category: "noticeCenter", order: 20, component: MessagesNoticeSource }, OWNER);
