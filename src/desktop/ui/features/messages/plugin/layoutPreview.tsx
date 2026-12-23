import { MessageCircle } from "lucide-react";
import { isBuiltinEnabled } from "../../plugin-kernel/builtinSwitches";
import { registerCollapsedLayoutItems, registerCollapsedPreviewGlyph } from "../../plugin-kernel/layoutPreviewRegistry";
import { OWNER } from "./owner.ts";
import { anyChatSourceOn } from "./sourceSwitches.ts";

registerCollapsedPreviewGlyph("unread", (id) => (id === "unread" ? <MessageCircle size={13} strokeWidth={2.2} /> : null));

registerCollapsedLayoutItems(OWNER, ({ plugins, t }) => {
  const config = plugins?.find((plugin) => plugin.id === OWNER)?.config ?? {};
  return isBuiltinEnabled(plugins, OWNER) && anyChatSourceOn(config) ? [["unread", t.settings.collapsedItems.item.unread]] : [];
});
