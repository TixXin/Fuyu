import { memo, useCallback, useSyncExternalStore } from "react";
import { BookmarkPlus, Braces, Check, Copy, FileImage, ImageIcon, Link2, Pencil, ScanText, Sparkles, SquareTerminal, Star, Trash2, WandSparkles, X } from "lucide-react";
import { RowMenu, type RowMenuItem } from "../../components/list/RowMenu";
import { formatAgo } from "../../components/list/formatAgo";
import { useLocale, useTranslation } from "../../i18n";
import { readClipboardImageOcr, type ClipboardCopyAs, type ClipboardHistoryItem } from "./api";
import { showsImage } from "./fileEntry";
import { ClipboardEntryIcon } from "./ClipboardEntryIcon";
import { contentKind, linkLabel } from "./contentKind";
import { fileFolder, fileImageLabel, sourceName } from "./fileEntry";
import { getClipboardActions, getClipboardActionsForItem, resolveClipboardActionLabel, subscribeClipboardActions } from "./host/actions.mjs";
import { formatBytes } from "../../utils/bytes";
import { isMacOS } from "../../lib/platform";

export const ClipboardHistoryItemRow = memo(function ClipboardHistoryItemRow({
  item,
  now,
  onElementRef,
  isEditingNote,
  noteDraft,
  isSavingNote,
  isConfirmingDelete,
  copied,
  menuOpen,
  isBookmarked = false,
  onMenuOpenChange,
  onCopy,
  onToggleFavorite,
  onStartEditNote,
  onNoteDraftChange,
  onSaveNote,
  onCancelEditNote,
  onDelete,
  onTag,
  onTools,
  onBookmark,
}: {
  item: ClipboardHistoryItem;
  now: number;
  onElementRef: (id: string, node: HTMLElement | null) => void;
  isEditingNote: boolean;
  noteDraft: string;
  isSavingNote: boolean;
  isConfirmingDelete: boolean;
  copied: ClipboardCopyAs | null;
  menuOpen: boolean;
  isBookmarked?: boolean;
  onMenuOpenChange: (id: string, open: boolean) => void;
  onCopy: (id: string, copyAs?: ClipboardCopyAs) => void;
  onToggleFavorite: (id: string) => void;
  onStartEditNote: (item: ClipboardHistoryItem) => void;
  onNoteDraftChange: (value: string) => void;
  onSaveNote: (id: string) => void;
  onCancelEditNote: () => void;
  onDelete: (id: string) => void;
  onTag?: (tag: string) => void;
  onTools?: (id: string, page: "transforms" | "ai") => void;
  onBookmark?: (url: string) => void;
}) {
  const t = useTranslation();
  const locale = useLocale().locale === "en" ? "en" : "zh";
  const text = t.clipboard;
  const copyText = text.popup.actions.copy;
  useSyncExternalStore(subscribeClipboardActions, getClipboardActions);
  const pluginActions = getClipboardActionsForItem(item);
  const image = item.kind === "image" ? item.image : undefined;
  const kind = contentKind(item);
  const main = item.kind === "image" && image ? text.imageLabel(image.width, image.height) : kind?.kind === "link" ? linkLabel(kind.url) : item.preview;
  const extraFiles = item.kind === "files" && item.files && item.files.length > 1 ? item.files.length - 1 : 0;
  const meta = [
    kind ? text.popup.actions.kinds[kind.kind] : null,
    sourceName(item, t.settings.project.appName, text.popup.screenshotSource, t.clipboardPrivacy.otherDevice),
    formatAgo(item.copiedAt, now, t.common.ago),
    fileImageLabel(item, formatBytes),
    item.kind === "files" && item.files?.[0] ? fileFolder(item.files[0]) : null,
    extraFiles > 0 ? text.moreFiles(extraFiles) : null,
    item.truncated ? t.clipboardPrivacy.truncated : null,
    item.note,
  ].filter((part): part is string => Boolean(part));

  const linkUrl = kind?.kind === "link" ? kind.url.href : null;
  const handleRef = useCallback(
    (node: HTMLElement | null) => {
      onElementRef(item.id, node);
    },
    [item.id, onElementRef],
  );
  const handleMenuOpenChange = useCallback(
    (open: boolean) => {
      onMenuOpenChange(item.id, open);
    },
    [item.id, onMenuOpenChange],
  );
  const menu: RowMenuItem[] = [
    { key: "note", label: text.noteAction, icon: <Pencil size={14} strokeWidth={2} />, onSelect: () => onStartEditNote(item) },
    ...(item.kind === "text" && onTools
      ? [
          { key: "transforms", label: copyText.transform, icon: <WandSparkles size={14} strokeWidth={2} />, onSelect: () => onTools(item.id, "transforms") },
          ...(item.masked ? [] : [{ key: "ai", label: copyText.ai, icon: <Sparkles size={14} strokeWidth={2} />, onSelect: () => onTools(item.id, "ai") }]),
        ]
      : []),
    ...(item.kind === "image"
      ? [
          { key: "file", label: isMacOS ? text.copyAsFileMac : text.copyAsFile, icon: <FileImage size={14} strokeWidth={2} />, onSelect: () => onCopy(item.id, "file") },
          { key: "path", label: text.copyPath, icon: <SquareTerminal size={14} strokeWidth={2} />, onSelect: () => onCopy(item.id, "path") },
        ]
      : []),
    ...(showsImage(item)
      ? [
          {
            key: "text",
            label: item.ocrText ? text.copyOcrText : text.readOcrText,
            icon: <ScanText size={14} strokeWidth={2} />,
            onSelect: () => {
              if (item.ocrText) onCopy(item.id, "text");
              else void readClipboardImageOcr(item.id).then((found) => { if (found.trim()) onCopy(item.id, "text"); }).catch((error: unknown) => console.error("Failed to read clipboard image text", error));
            },
          },
        ]
      : []),
    ...(linkUrl && onBookmark
      ? [{ key: "bookmark", label: isBookmarked ? text.links.bookmarked : text.links.bookmark, icon: <BookmarkPlus size={14} strokeWidth={2} />, disabled: isBookmarked, onSelect: () => onBookmark(linkUrl) }]
      : []),
    ...pluginActions.map((spec) => ({
      key: `plugin:${spec.id}`,
      label: resolveClipboardActionLabel(spec.label, locale),
      icon: <WandSparkles size={14} strokeWidth={2} />,
      onSelect: () => void Promise.resolve(spec.run({ item, locale })).catch((error: unknown) => console.error(`Clipboard action ${spec.id} failed`, error)),
    })),
    {
      key: "delete",
      label: isConfirmingDelete ? text.confirmDelete : text.deleteItem,
      icon: <Trash2 size={14} strokeWidth={2} />,
      danger: true,
      keepOpen: !isConfirmingDelete,
      confirming: isConfirmingDelete,
      onSelect: () => onDelete(item.id),
    },
  ];

  const className = ["island-list-row", menuOpen ? "island-list-row--menu" : ""].filter(Boolean).join(" ");
  return (
    <article className={className} role="listitem" ref={handleRef} data-clipboard-id={item.kind === "text" ? item.id : undefined}>
      <button className="island-list-row__hit" type="button" aria-label={`${text.copyBack}: ${main}`} onClick={() => onCopy(item.id)} />
      <span className="island-list-row__lead" aria-hidden="true">
        {item.kind === "image" ? (
          image?.thumbnailDataUrl ? <img src={image.thumbnailDataUrl} alt="" loading="lazy" decoding="async" /> : <ImageIcon size={16} strokeWidth={1.8} />
        ) : item.kind === "files" && item.fileImage ? (
          <img src={item.fileImage.thumbnailDataUrl} alt="" loading="lazy" decoding="async" />
        ) : kind?.kind === "color" ? (
          <span className="clipboard-swatch" style={{ background: `rgba(${kind.color.r}, ${kind.color.g}, ${kind.color.b}, ${kind.color.a})` }} />
        ) : kind?.kind === "link" ? (
          <Link2 size={16} strokeWidth={1.8} />
        ) : kind?.kind === "json" ? (
          <Braces size={16} strokeWidth={1.8} />
        ) : (
          <ClipboardEntryIcon item={item} />
        )}
      </span>
      <span className="island-list-row__text">
        <span className={`island-list-row__main${item.masked || kind?.kind === "color" || kind?.kind === "json" ? " island-list-row__main--mono" : ""}`}>{main}</span>
        {isEditingNote ? (
          <form
            className="island-list-row__editor"
            onSubmit={(event) => {
              event.preventDefault();
              onSaveNote(item.id);
            }}
          >
            <input
              autoFocus
              value={noteDraft}
              maxLength={160}
              placeholder={text.notePlaceholder}
              aria-label={text.noteInputLabel}
              disabled={isSavingNote}
              onChange={(event) => onNoteDraftChange(event.currentTarget.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  event.preventDefault();
                  event.stopPropagation();
                  onCancelEditNote();
                }
              }}
            />
            <button className="island-list-icon-button" type="submit" aria-label={text.saveNote} disabled={isSavingNote}>
              <Check size={14} strokeWidth={2.4} />
            </button>
            <button className="island-list-icon-button" type="button" aria-label={text.cancelEditNote} disabled={isSavingNote} onClick={onCancelEditNote}>
              <X size={14} strokeWidth={2.4} />
            </button>
          </form>
        ) : copied ? (
          <span className="island-list-row__meta island-list-row__meta--accent" role="status">
            <span>{text.copied}</span>
          </span>
        ) : (
          <span className="island-list-row__meta">
            {item.tags?.map((tag) => (
              <button key={tag} className="island-list-tag" type="button" aria-label={text.filterByTag(tag)} onClick={() => onTag?.(tag)}>
                #{tag}
              </button>
            ))}
            {meta.map((part, index) => (
              <span key={index}>{index > 0 ? `· ${part}` : part}</span>
            ))}
          </span>
        )}
      </span>
      {item.favorite && (
        <span className="island-list-row__mark" aria-hidden="true">
          <Star size={14} strokeWidth={2.2} fill="currentColor" />
        </span>
      )}
      <span className="island-list-row__actions">
        <button
          className={`island-list-icon-button${item.favorite ? " island-list-icon-button--on" : ""}`}
          type="button"
          aria-label={item.favorite ? text.unfavoriteItem : text.favoriteItem}
          title={item.favorite ? text.unfavoriteItem : text.favoriteItem}
          aria-pressed={Boolean(item.favorite)}
          onClick={() => onToggleFavorite(item.id)}
        >
          <Star size={14} strokeWidth={2.2} fill={item.favorite ? "currentColor" : "none"} />
        </button>
        <button className="island-list-icon-button" type="button" aria-label={text.copyBack} title={text.copyBack} onClick={() => onCopy(item.id)}>
          {copied === "original" ? <Check className="save-check-icon" size={14} strokeWidth={2.6} /> : <Copy size={14} strokeWidth={2.2} />}
        </button>
        <RowMenu label={t.common.more} items={menu} onOpenChange={handleMenuOpenChange} />
      </span>
    </article>
  );
});
