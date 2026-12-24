import { lazy, type ComponentProps } from "react";
import { Bell } from "lucide-react";
import { pageIconComponent } from "../../../components/island-widget/pageIcons";
import { useTranslation, type Translations } from "../../../i18n";
import { useTrackArt } from "../../../lib/now-playing/trackArt";
import { defineSlot, type IslandCollapsedMeta, type IslandHeaderMeta, type IslandPageMeta } from "../../plugin-kernel/slots";
import { runIslandAction, useIslandContributed } from "../../plugin-kernel/useIslandContributions";
import { firstUnreadSource, NO_CHAT_UNREAD, otherChatUnread } from "../feed/chatUnread.ts";
import { resolveMessageSource } from "../island/messageSource";
import type { MessagesPanel as MessagesPanelComponent } from "../Messages";
import { MessageSourceIcon } from "../MessageSourceIcon";
import { messagesIsland } from "./islandState";
import { OWNER } from "./owner.ts";
import { islandPage } from "./page.ts";
import { UnreadItem } from "./UnreadItem";
import { useMessageLayout } from "./useSourceSwitches";

const MessageArrivalsPanel = lazy(() => import("../arrivals/MessageArrivalsPanel").then((m) => ({ default: m.MessageArrivalsPanel })));
const MessagesPanel = lazy(() => import("../Messages").then((m) => ({ default: m.MessagesPanel })));

type Panel = ComponentProps<typeof MessagesPanelComponent>;

type MessagesPageProps = {
  features: Panel["enabledSources"];
  onOpenSettings: (section: "mail") => void;
};

type HeaderContext = {
  page: string;
  features: { pageLayout?: { icons?: Readonly<Record<string, string>> } };
  withShortcut: (label: string, target: "qq") => string;
  isPageShown: (target: "qq") => boolean;
};

const ignoreMeasure = () => {};

const pageSlot = defineSlot<MessagesPageProps, IslandPageMeta<Readonly<Record<string, unknown>>>>("island.page/v1");

function MessagesPage({ features, onOpenSettings }: MessagesPageProps) {
  const playing = useIslandContributed().hints.has("media.playing");
  const art = useTrackArt();
  const messages = messagesIsland.use();
  const layout = useMessageLayout();
  if (!messages) return null;
  const { mail: qqMail, qq: qqNotifications, wechat: wechatReminders, im: imSources, enabledSources, source: messageSource, panel: messagePanel, open: openMessages } = messages;
  const shownArrivals = messagePanel?.arrivals ?? messagePanel?.closingArrivals ?? null;
  return (
    <div className="message-panel">
      {messagePanel && shownArrivals ? (
        <MessageArrivalsPanel arrivals={shownArrivals} onOpen={messagePanel.open} onAction={messagePanel.runAction} onMeasure={messagePanel.arrivals ? messagePanel.measure : ignoreMeasure} onShowAll={messagePanel.showAll} onClearAll={messagePanel.clearAll} media={{
          playing,
          cover: art?.cover ?? null,
          sourceIcon: art?.sourceIcon ?? null,
          sourceLabel: art?.sourceLabel ?? null,
          controllable: art?.controllable,
          onPrevious: () => void runIslandAction("media.previous"),
          onPlayPause: () => void runIslandAction("media.play-pause"),
          onNext: () => void runIslandAction("media.next"),
        }} />
      ) : (
        <MessagesPanel
          qqMail={qqMail}
          qqNotifications={qqNotifications}
          wechatReminders={wechatReminders}
          imSources={imSources}
          source={messageSource}
          enabledSources={enabledSources ?? features}
          onSourceChange={openMessages}
          onOpenMailSettings={() => onOpenSettings("mail")}
          layout={layout}
        />
      )}
    </div>
  );
}

const headerSlot = defineSlot<HeaderContext, IslandHeaderMeta<HeaderContext>>("island.header/v1");

function MessagesButton({ page, features, withShortcut }: HeaderContext) {
  const t = useTranslation();
  const messages = messagesIsland.use();
  const { total, counts } = messages?.unread ?? NO_CHAT_UNREAD;
  const messageBadgeLabel = t.messages.badge(counts.qq ?? 0, Boolean(counts.wechat), otherChatUnread(counts).count);
  const defaultSource = messages?.enabledSources ? resolveMessageSource("qq", messages.enabledSources) : "qq";
  const target = firstUnreadSource(counts) ?? defaultSource;
  const Icon = pageIconComponent(features.pageLayout?.icons?.qq, Bell) ?? Bell;
  return (
    <button
      className={`icon-button island-message-button${page === "qq" ? " island-message-button--active" : ""}`}
      type="button"
      aria-label={withShortcut(t.messages.label(messageBadgeLabel), "qq")}
      aria-pressed={page === "qq"}
      onClick={() => messages?.open(target)}
    >
      <Icon size={16} strokeWidth={1.5} absoluteStrokeWidth />
      {total > 0 && <span className="island-message-button__dot" aria-hidden="true" />}
    </button>
  );
}

pageSlot.add({ ...islandPage, component: MessagesPage }, OWNER);
headerSlot.add({ id: "messages", order: 20, enabled: ({ isPageShown }) => isPageShown("qq"), component: MessagesButton }, OWNER);

type CollapsedContext = {
  t: Translations;
  hints: ReadonlySet<string>;
};

const collapsedSlot = defineSlot<CollapsedContext, IslandCollapsedMeta<CollapsedContext>>("island.collapsed/v1");

function MailItem({ t }: CollapsedContext) {
  const messages = messagesIsland.use();
  return (
    <button className="island-message-button island-message-button--compact qq-mail-badge" type="button" aria-label={t.messages.newMailLabel} onClick={() => messages?.open("qqMail")}>
      <MessageSourceIcon source="qqMail" size={16} account={messages?.mail.previewAccount} />
      <span className="island-message-button__dot" aria-hidden="true" />
    </button>
  );
}

collapsedSlot.add({ id: "unread", order: 18, shown: ({ hints }) => hints.has("messages.unread"), component: UnreadItem }, OWNER);
collapsedSlot.add({ id: "mail", order: 20, shown: ({ hints }) => hints.has("messages.mail"), component: MailItem }, OWNER);
