import type { ReactNode } from "react";
import { useTrackArt } from "../../../lib/now-playing/trackArt";
import { defineSlot } from "../../plugin-kernel/slots";
import { PluginNotificationActions } from "../island/PluginNotificationActions";
import { CollapsedMessageContent } from "../CollapsedMessageContent";
import { useTranslation } from "../../../i18n";
import { runIslandAction } from "../../plugin-kernel/useIslandContributions";
import { BarIcons } from "../island/BarIcons";
import { messagePreviewText } from "../messagePreview";
import { NotchMessageLeading, NotchMessageTrailing } from "../island/NotchMessage";
import { withTrackArt } from "../island/trackPreview.ts";
import { messagesIsland } from "./islandState";
import { OWNER } from "./owner.ts";

type SummaryContext = { enabled: boolean; bodyOnly: boolean; grow?: boolean; children: ReactNode };

const summarySlot = defineSlot<SummaryContext>("island.line/v1");
const lineSlot = defineSlot<object>("island.line/v1");

function usePreview() {
  return withTrackArt(messagesIsland.use()?.preview ?? null, useTrackArt());
}

function MessageSummary({ enabled, bodyOnly, grow = false, children }: SummaryContext) {
  const preview = usePreview();
  return <CollapsedMessageContent preview={preview} enabled={enabled} bodyOnly={bodyOnly} grow={grow}>{children}</CollapsedMessageContent>;
}

function MessageLeading() {
  const preview = usePreview();
  return preview ? <NotchMessageLeading preview={preview} /> : null;
}

function MessageTrailing() {
  const preview = usePreview();
  return preview ? <NotchMessageTrailing preview={preview} /> : null;
}

function MessageBarIcons() {
  const t = useTranslation();
  const messages = messagesIsland.use();
  const preview = messages?.preview;
  if (!preview || !messages.barIcons?.length) return null;
  const label = t.messages.openPreview(messagePreviewText(preview, t.messages), t.messages.sourceLabels[preview.source]);
  return <BarIcons icons={messages.barIcons} label={label} onOpen={() => runIslandAction("messages.preview")} />;
}

function MessageActions() {
  const messages = messagesIsland.use();
  const notification = messages?.preview?.source === "plugin" ? messages.plugin.notification : null;
  return notification && messages ? <PluginNotificationActions actions={notification.actions} onAction={messages.plugin.runAction} /> : null;
}

summarySlot.add({ id: "messages.summary", component: MessageSummary }, OWNER);
lineSlot.add({ id: "messages.leading", component: MessageLeading }, OWNER);
lineSlot.add({ id: "messages.trailing", component: MessageTrailing }, OWNER);
lineSlot.add({ id: "messages.icons", component: MessageBarIcons }, OWNER);
lineSlot.add({ id: "messages.actions", component: MessageActions }, OWNER);
