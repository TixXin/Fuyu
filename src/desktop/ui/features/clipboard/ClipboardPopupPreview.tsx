import { Fragment, useEffect, useState } from "react";
import { Copy, RotateCw, ScanText } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { ImageCover } from "../../lib/image-translate/drawCover";
import { copyClipboardItem, readClipboardImageOcr, type ClipboardHistoryItem, type ClipboardSnippet } from "./api";
import { ClipboardImageViewer } from "./ClipboardImageViewer";
import { ClipboardKindPane } from "./ClipboardKindPane";
import { contentKind } from "./contentKind";
import { previewMetaRows } from "./previewMeta";

export function ClipboardPopupPreview({
  entry,
  snippet,
  linkPreview = false,
  imageZoom = false,
  covers,
  translateNotice,
  onImageReady,
  onPasteText,
}: {
  entry?: ClipboardHistoryItem;
  snippet?: ClipboardSnippet;
  linkPreview?: boolean;
  imageZoom?: boolean;
  covers?: readonly ImageCover[];
  translateNotice?: string | null;
  onImageReady?: (image: HTMLImageElement) => void;
  onPasteText?: (text: string) => void;
}) {
  const t = useTranslation();
  const text = t.clipboard.popup.preview;
  const entryId = entry?.id;
  const [ocrState, setOcrState] = useState<"idle" | "busy" | "empty" | "error">("idle");
  const [liveOcr, setLiveOcr] = useState<string | null>(null);
  const [copiedOcr, setCopiedOcr] = useState(false);

  useEffect(() => {
    setOcrState("idle");
    setLiveOcr(null);
    setCopiedOcr(false);
  }, [entryId]);

  if (!entry && !snippet) return <aside className="clipboard-popup__pane" aria-label={text.label} />;

  if (snippet) {
    return (
      <aside className="clipboard-popup__pane" aria-label={text.label}>
        <span className="clipboard-popup__pane-head">{snippet.title}</span>
        <div className="clipboard-popup__pane-body">{snippet.text}</div>
      </aside>
    );
  }
  const item = entry as ClipboardHistoryItem;
  const image = item.kind === "image" ? item.image : item.kind === "files" && item.files?.length === 1 ? item.fileImage : undefined;
  const shownOcr = item.ocrText?.trim() ? item.ocrText : liveOcr;
  const fullText = item.masked ? item.preview : item.text ?? item.preview;
  const kind = contentKind(item);
  const kindName = kind ? t.clipboard.popup.actions.kinds[kind.kind] : null;
  const head = image
    ? text.image(image.width, image.height, Math.max(1, Math.round(image.byteSize / 1024)))
    : item.kind === "files"
      ? text.files(item.files?.length ?? 1)
      : `${kindName ? `${kindName} · ` : ""}${text.text([...fullText].length)}`;
  const copiedAt = new Intl.DateTimeFormat(t.localeTag, { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" }).format(item.copiedAt);
  const metaRows = previewMetaRows(item, copiedAt, {
    source: text.source,
    copiedAt: text.copiedAt,
    note: text.note,
    tags: text.tags,
    none: text.none,
    appName: t.settings.project.appName,
    screenshotSource: t.clipboard.popup.screenshotSource,
    otherDevice: t.clipboardPrivacy.otherDevice,
  });

  const runOcr = () => {
    if (ocrState === "busy") return;
    setOcrState("busy");
    void readClipboardImageOcr(item.id)
      .then((found) => {
        const trimmed = found.trim();
        if (trimmed) {
          setLiveOcr(trimmed);
          setOcrState("idle");
        } else {
          setOcrState("empty");
        }
      })
      .catch((error: unknown) => {
        console.error("Failed to read clipboard image text", error);
        setOcrState("error");
      });
  };

  const copyOcr = () => {
    if (!shownOcr) return;
    if (onPasteText) {
      onPasteText(shownOcr);
      setCopiedOcr(true);
      return;
    }
    void copyClipboardItem(item.id, "text")
      .then(() => setCopiedOcr(true))
      .catch((error: unknown) => console.error("Failed to copy recognized image text", error));
  };

  return (
    <aside className="clipboard-popup__pane" aria-label={text.label}>
      <span className="clipboard-popup__pane-head">{head}</span>
      {image ? (
        <div className="clipboard-popup__pane-image">
          <ClipboardImageViewer
            id={item.id}
            version={item.kind === "image" && item.editedAt ? item.hash : undefined}
            thumbnail={image.thumbnailDataUrl}
            width={image.width}
            height={image.height}
            controls={imageZoom}
            covers={covers}
            onImageReady={onImageReady}
          />
          {item.kind === "files" && <p className="clipboard-popup__pane-files">{item.files?.[0]}</p>}
          {translateNotice && <span className="clipboard-ocr__status" role="status" title={translateNotice}>{translateNotice}</span>}
          {shownOcr && <p><b>{text.ocr}</b>{shownOcr}</p>}
          <div className="clipboard-ocr__bar">
            {shownOcr ? (
              <>
                <button type="button" className="clipboard-ocr__button" onClick={copyOcr}>
                  <Copy size={12} aria-hidden="true" />
                  {copiedOcr ? text.copiedOcr : text.copyOcr}
                </button>
                <button type="button" className="clipboard-ocr__button" disabled={ocrState === "busy"} onClick={runOcr}>
                  <RotateCw size={12} aria-hidden="true" />
                  {ocrState === "busy" ? text.readingOcr : text.rereadOcr}
                </button>
              </>
            ) : (
              <button type="button" className="clipboard-ocr__button" disabled={ocrState === "busy"} onClick={runOcr}>
                <ScanText size={12} aria-hidden="true" />
                {ocrState === "busy" ? text.readingOcr : text.readOcr}
              </button>
            )}
            {ocrState === "empty" && <span className="clipboard-ocr__status" role="status">{text.noOcr}</span>}
            {ocrState === "error" && <span className="clipboard-ocr__status" role="status">{t.clipboard.popup.actions.failed}</span>}
          </div>
        </div>
      ) : kind ? (
        <ClipboardKindPane kind={kind} source={fullText} linkPreview={linkPreview} onPasteText={(value) => onPasteText?.(value)} />
      ) : item.kind === "files" ? (
        <ul className="clipboard-popup__pane-body clipboard-popup__pane-files">
          {(item.files ?? [item.preview]).map((path) => <li key={path}>{path}</li>)}
        </ul>
      ) : (
        <div className={`clipboard-popup__pane-body${item.masked ? " clipboard-popup__pane-body--mono" : ""}`}>
          {fullText}
          {item.masked && <p className="clipboard-popup__pane-note">{text.masked}</p>}
        </div>
      )}
      <dl className="clipboard-popup__pane-meta">
        {metaRows.map((row) => (
          <Fragment key={row.key}>
            <dt>{row.label}</dt>
            <dd className={row.multiline ? "clipboard-popup__pane-meta-note" : undefined}>{row.value}</dd>
          </Fragment>
        ))}
      </dl>
    </aside>
  );
}
