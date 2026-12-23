import { useCallback, useEffect, useRef, useState } from "react";
import { useErrorText, useTranslation } from "../../i18n";
import { ClipboardPopupPreview } from "../../features/clipboard/ClipboardPopupPreview";
import { ClipboardPreviewEditor } from "../../features/clipboard/ClipboardPreviewEditor";
import { showsImage } from "../../features/clipboard/fileEntry";
import { useClipboardPreviewCommand } from "../../features/clipboard/useClipboardPreviewCommand";
import {
  clipboardImageUrl, listenClipboardPreviewClosing, pasteClipboardText, listenClipboardPreviewItem, listenClipboardPreviewLayout, listenClipboardPreviewOpened,
  readClipboardImageWords, reportClipboardPreview, setClipboardPreviewSize, type ClipboardPreviewPayload, type ClipboardPreviewSide,
} from "../../features/clipboard/api";
import type { ClipboardPreviewReport, ClipboardPreviewSize, ClipboardPreviewSizeRequest } from "../../features/clipboard/previewCommands";
import type { CoverAnnotation } from "../../features/screenshot/annotations";
import type { PicturePixels } from "../../features/screenshot/translateInPlace";
import { addBoundedSet } from "../../lib/boundedCache";
import { noticeTime } from "../../lib/noticeTime";
import { useWindowLight } from "../../lib/theme/useWindowLight";
import { useWindowAccent } from "../../lib/theme/useWindowAccent";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import { useInPlaceTranslation } from "../screenshot/useInPlaceTranslation";
import { ClipboardPreviewBar } from "./ClipboardPreviewBar";
import { ClipboardPreviewEdges } from "./ClipboardPreviewEdges";
import { ClipboardImageEditor } from "./ClipboardImageEditor";
import "../../features/clipboard/ClipboardPopup.css";
import "./ClipboardPreviewWindow.css";

const PREFETCHED_LIMIT = 256;
const NOTICE_MS = 3_500;
const prefetched = new Set<string>();

function prefetch(ids: readonly string[]) {
  for (const id of ids) {
    if (prefetched.has(id)) {
      addBoundedSet(prefetched, id, PREFETCHED_LIMIT);
      continue;
    }
    addBoundedSet(prefetched, id, PREFETCHED_LIMIT);
    const image = new Image();
    image.decoding = "async";
    image.src = clipboardImageUrl(id);
  }
}

function samplePixels(image: HTMLImageElement | null): PicturePixels | null {
  if (!image || image.naturalWidth === 0 || image.naturalHeight === 0) return null;
  try {
    const canvas = document.createElement("canvas");
    canvas.width = image.naturalWidth;
    canvas.height = image.naturalHeight;
    const context = canvas.getContext("2d");
    if (!context) return null;
    context.drawImage(image, 0, 0);
    const data = context.getImageData(0, 0, canvas.width, canvas.height).data;
    return { width: canvas.width, height: canvas.height, data };
  } catch {
    return null;
  }
}

const report = (message: ClipboardPreviewReport) => void reportClipboardPreview(message).catch((error: unknown) => console.error("Failed to report to the clipboard window", error));

export function ClipboardPreviewWindow() {
  const t = useTranslation();
  const errorText = useErrorText();
  const text = t.clipboard.popup.actions;
  const light = useWindowLight();
  useWindowAccent();
  useWindowSkin();
  const [payload, setPayload] = useState<ClipboardPreviewPayload | null>(null);
  const [side, setSide] = useState<ClipboardPreviewSide>("right");
  const [size, setSize] = useState<ClipboardPreviewSize>("standard");
  const [pinned, setPinned] = useState(false);
  const [opened, setOpened] = useState(0);
  const [closing, setClosing] = useState(false);
  const [editing, setEditing] = useState(false);
  const [covers, setCovers] = useState<readonly CoverAnnotation[]>([]);
  const [translateNotice, setTranslateNotice] = useState<string | null>(null);
  const imageRef = useRef<HTMLImageElement | null>(null);

  useEffect(() => {
    let cancelled = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (cancelled ? stop() : stops.push(stop));
    void Promise.all([
      listenClipboardPreviewItem((next) => {
        setPayload(next);
        prefetch(next.prefetch);
      }).then(keep),
      listenClipboardPreviewOpened((next) => {
        setSide(next);
        setClosing(false);
        setPinned(false);
        setEditing(false);
        setOpened((count) => count + 1);
      }).then(keep),
      listenClipboardPreviewLayout((layout) => {
        setSide(layout.side);
        setSize(layout.size);
      }).then(keep),
      listenClipboardPreviewClosing(() => setClosing(true)).then(keep),
    ]).then(() => {
      if (!cancelled) report({ type: "ready" });
    }).catch((error: unknown) => console.error("Failed to listen for clipboard preview events", error));
    return () => {
      cancelled = true;
      stops.forEach((stop) => stop());
    };
  }, []);

  const changeSize = useCallback((next: ClipboardPreviewSizeRequest) => {
    void setClipboardPreviewSize(next).catch((error: unknown) => console.error("Failed to resize the clipboard preview", error));
  }, []);

  const togglePin = () => {
    const next = !pinned;
    setPinned(next);
    report({ type: "pinned", pinned: next });
  };

  const item = payload?.item;
  const itemId = item?.id ?? "";
  const hasImage = Boolean(item && showsImage(item));
  const editable = item?.kind === "text" || (item?.kind === "image" && Boolean(item.image));

  useEffect(() => {
    imageRef.current = null;
    setCovers([]);
    setTranslateNotice(null);
  }, [itemId, editing]);

  useEffect(() => {
    if (!translateNotice) return;
    const timer = window.setTimeout(() => setTranslateNotice(null), noticeTime(translateNotice, NOTICE_MS));
    return () => window.clearTimeout(timer);
  }, [translateNotice]);

  const inPlace = useInPlaceTranslation(hasImage && !editing && !closing ? `${itemId}:${opened}` : "none", covers, {
    readWords: () => readClipboardImageWords(itemId),
    picture: () => samplePixels(imageRef.current),
    add: (next) => setCovers((current) => [...current, ...next]),
    remove: (drop) => setCovers((current) => current.filter((entry) => !drop.includes(entry))),
    notify: setTranslateNotice,
    errorText,
    words: {
      translating: t.screenshot.inPlace.translating,
      nothing: t.clipboard.popup.preview.noOcr,
      notConfigured: t.screenshot.inPlace.notConfigured,
      partial: t.screenshot.inPlace.partial,
    },
  });

  useClipboardPreviewCommand((command) => {
    if (command.type === "edit" && editable) setEditing(true);
    else if (command.type === "translate" && hasImage && !editing) inPlace.toggle();
  });

  useEffect(() => {
    if (!hasImage || editing) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey || event.target instanceof HTMLTextAreaElement || event.target instanceof HTMLInputElement) return;
      if (event.key.toLowerCase() === "t") {
        event.preventDefault();
        inPlace.toggle();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [editing, hasImage, inPlace]);

  const words = t.clipboard.previewWindow;
  const hint = editing && editable
    ? { key: "Esc", text: text.cancel }
    : pinned
    ? { key: "Esc", text: words.pinnedHint }
    : { key: text.spaceKey, text: payload?.holding ? (payload.stay ? words.releaseToKeep : text.releaseToClose) : text.closePreview };
  return (
    <div
      className={`clipboard-preview-window clipboard-preview-window--${side} clipboard-preview-window--${size}${closing ? " clipboard-preview-window--out" : ""}${light ? " island-light" : ""}`}
      onPointerEnter={() => report({ type: "pointer", inside: true })}
      onPointerLeave={() => report({ type: "pointer", inside: false })}
    >
      <section key={opened} className="clipboard-popup clipboard-preview" aria-label={t.clipboard.popup.preview.label}>
        <ClipboardPreviewBar
          hint={hint}
          size={size}
          pinned={pinned}
          editing={editing}
          editLabel={item?.kind === "image" ? words.image.edit : undefined}
          translateLabel={t.screenshot.inPlace.labels[inPlace.state]}
          translating={inPlace.state === "busy"}
          translated={inPlace.state === "shown"}
          onTranslate={hasImage ? inPlace.toggle : undefined}
          onEdit={editable ? () => setEditing(true) : undefined}
          onSize={changeSize}
          onTogglePin={togglePin}
          onClose={() => report({ type: "close" })}
        />
        {item && editing && editable && (item.kind === "image"
          ? <ClipboardImageEditor key={item.id} item={item} onDone={() => setEditing(false)} />
          : <ClipboardPreviewEditor key={item.id} item={item} onDone={() => setEditing(false)} />)}
        {item && !(editing && editable) && (
          <div key={item.id} className="clipboard-preview__content">
            <ClipboardPopupPreview
              entry={item}
              imageZoom
              covers={covers}
              translateNotice={translateNotice}
              onImageReady={(image) => { imageRef.current = image; }}
              linkPreview={payload.linkPreview}
              onPasteText={(value) => void pasteClipboardText(value).catch((error: unknown) => console.error("Failed to paste from the preview", error))}
            />
          </div>
        )}
      </section>
      <ClipboardPreviewEdges />
    </div>
  );
}
