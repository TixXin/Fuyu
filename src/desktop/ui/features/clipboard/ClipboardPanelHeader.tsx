import { SlidersHorizontal, Trash2 } from "lucide-react";
import { RowMenu, type RowMenuGroup } from "../../components/list/RowMenu";
import { ViewPillContent } from "../../components/list/ViewPill";
import { useTranslation } from "../../i18n";
import type { ClipboardHistorySettings, ClipboardSecretHandling } from "./api";
import type { ClipboardView } from "./useClipboardHistoryList";

const SECRET_MODES: readonly ClipboardSecretHandling[] = ["mask", "skip", "keep"];

export function ClipboardPanelHeader({
  view,
  query,
  tags,
  itemCount,
  isConfirmingClear,
  extras = [],
  settings,
  onUpdateSettings,
  onViewChange,
  onTag,
  onClear,
}: {
  view: ClipboardView;
  query: string;
  tags: string[];
  itemCount: number;
  isConfirmingClear: boolean;
  extras?: { key: string; label: string; pressed: boolean; onSelect: () => void }[];
  settings?: Pick<ClipboardHistorySettings, "secrets" | "pinFavorites">;
  onUpdateSettings?: (patch: Partial<ClipboardHistorySettings>) => void;
  onViewChange: (view: ClipboardView) => void;
  onTag: (tag: string) => void;
  onClear: () => void;
}) {
  const t = useTranslation();
  const text = t.clipboard;
  const views: [ClipboardView, string][] = [["all", text.all], ["favorites", text.favorites], ["images", text.images], ["files", text.files]];
  const tagQuery = query.trim().toLowerCase();
  const inExtra = extras.some((extra) => extra.pressed);
  const secrets = settings?.secrets ?? "mask";
  const pinFavorites = settings?.pinFavorites !== false;
  const viewMenu = text.viewMenu;
  const viewGroups: RowMenuGroup[] = [
    {
      key: "secrets",
      label: viewMenu.secretsGroup,
      selection: "radio",
      keepOpen: true,
      items: SECRET_MODES.map((mode) => ({
        key: `secrets:${mode}`,
        label: viewMenu.secrets[mode],
        selected: secrets === mode,
        onSelect: () => onUpdateSettings?.({ secrets: mode }),
      })),
    },
    {
      key: "display",
      label: viewMenu.displayGroup,
      selection: "checkbox",
      keepOpen: true,
      items: [
        {
          key: "pin-favorites",
          label: viewMenu.pinFavorites,
          selected: pinFavorites,
          onSelect: () => onUpdateSettings?.({ pinFavorites: !pinFavorites }),
        },
      ],
    },
  ];
  const hasCustomView = secrets !== "mask" || !pinFavorites;
  const viewSummary = `${viewMenu.label} · ${viewMenu.secretsShort[secrets]}`;

  return (
    <header className="island-list-bar">
      <div className="island-list-chips" role="group" aria-label={text.segments}>
        {views.map(([key, label]) => (
          <button key={key} className="island-list-chip" type="button" aria-pressed={!inExtra && view === key && !tagQuery.startsWith("#")} onClick={() => onViewChange(key)}>
            {label}
          </button>
        ))}
        {extras.map((extra) => (
          <button key={extra.key} className="island-list-chip" type="button" aria-pressed={extra.pressed} onClick={extra.onSelect}>
            {extra.label}
          </button>
        ))}
        {!inExtra && tags.map((tag) => (
          <button key={tag} className="island-list-chip island-list-chip--tag" type="button" aria-label={text.filterByTag(tag)} aria-pressed={tagQuery === `#${tag.toLowerCase()}`} onClick={() => onTag(tag)}>
            #{tag}
          </button>
        ))}
      </div>
      {!inExtra && <span className="island-list-count">{itemCount}</span>}
      {!inExtra && onUpdateSettings && (
        <RowMenu label={viewSummary} groups={viewGroups} buttonClassName="island-view-pill clipboard-view-pill">
          <ViewPillContent
            icon={<SlidersHorizontal size={12} strokeWidth={2} aria-hidden="true" />}
            label={viewMenu.short}
            activeDot={hasCustomView}
          />
        </RowMenu>
      )}
      {!inExtra && <RowMenu
        label={t.common.more}
        items={[
          {
            key: "clear",
            label: isConfirmingClear ? text.confirmClear : text.clearHistory,
            icon: <Trash2 size={14} strokeWidth={2} />,
            danger: true,
            disabled: itemCount === 0,
            keepOpen: !isConfirmingClear,
            confirming: isConfirmingClear,
            onSelect: onClear,
          },
        ]}
      />}
    </header>
  );
}
