import { ClipboardList } from "lucide-react";
import { clickOnly } from "../../../components/island-widget/clickOnly";
import { useWidgetFlash } from "../../../components/island-widget/useWidgetFlash";
import { WidgetEmpty, WidgetFrame } from "../../../components/island-widget/WidgetFrame";
import { WidgetOpenButton } from "../../../components/island-widget/WidgetOpenButton";
import { useTranslation } from "../../../i18n";
import { defineSlot, type IslandWidgetMeta, type IslandWidgetProps } from "../../plugin-kernel/slots";
import type { ClipboardRecentItem } from "../recent/api";
import { clipboardDesktop, clipboardIsland } from "./islandState";
import { CLIPBOARD_WIDGET } from "./widgets.ts";
import "./widget.css";

const ROW_PX = 26;
const HEAD_PX = 22;

const widgetSlot = defineSlot<IslandWidgetProps, IslandWidgetMeta>("island.widget/v1");

function ClipboardWidget({ height }: IslandWidgetProps) {
  const { islandWidgets: t, localeTag } = useTranslation();
  const desktop = clipboardDesktop.use();
  const island = clipboardIsland.use();
  const clipboard = island?.clipboard;
  const { flash, track } = useWidgetFlash();
  const rows = Math.max(1, Math.floor((height - HEAD_PX) / ROW_PX));
  const items: ClipboardRecentItem[] = desktop
    ? desktop.recent.items.slice(0, rows)
    : (clipboard?.clipboardHistory.items ?? []).slice(0, rows).map((item) => ({
        id: item.id,
        kind: item.kind,
        preview: item.preview || item.text || "",
        files: item.files?.length ?? 0,
        copiedAt: item.copiedAt,
      }));
  const conceal = desktop?.recent.conceal ?? false;
  const kindLabel = (item: ClipboardRecentItem) =>
    item.kind === "image" ? t.content.image : item.kind === "files" ? t.content.files(item.files) : t.content.clipboardText;
  const text = (item: ClipboardRecentItem) => {
    if (conceal) return `${kindLabel(item)} · ${new Date(item.copiedAt).toLocaleTimeString(localeTag, { hour: "2-digit", minute: "2-digit" })}`;
    return item.kind === "text" ? item.preview.replace(/\s+/g, " ") : kindLabel(item);
  };
  const copy = (item: ClipboardRecentItem) => {
    const run = desktop?.copy ?? clipboard?.copyClipboardHistoryItem;
    if (run) void track(() => run(item.id), { done: t.content.copied });
  };
  const openPage = desktop?.openPage ?? island?.openPage;
  const aside = openPage ? <WidgetOpenButton label={t.content.openClipboard} onOpen={openPage} /> : null;
  return (
    <WidgetFrame icon={ClipboardList} title={t.widgets.clipboard} aside={aside} flash={flash}>
      {items.length === 0 ? (
        <WidgetEmpty>{t.content.clipboardEmpty}</WidgetEmpty>
      ) : (
        <ul className="island-widget__list">
          {items.map((item) => (
            <li key={item.id}>
              <button className="clipboard-widget__item" type="button" title={`${text(item)}\n${t.content.clipboardCopyHint}`} onClick={clickOnly(() => copy(item))}>
                {text(item)}
              </button>
            </li>
          ))}
        </ul>
      )}
    </WidgetFrame>
  );
}

widgetSlot.add({ ...CLIPBOARD_WIDGET, component: ClipboardWidget }, CLIPBOARD_WIDGET.owner);
