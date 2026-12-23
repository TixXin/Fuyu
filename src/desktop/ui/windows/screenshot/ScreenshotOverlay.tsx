import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Magnifier } from "../../features/screenshot/Magnifier";
import { annotationArea, textSize } from "../../features/screenshot/annotations";
import { annotationAt } from "../../features/screenshot/annotationEdit";
import { cancelScreenshot, findScreenshotWords, finishScreenshot, openScreenshotLink, overlayLabel, quickAction, type ScreenshotAction } from "../../features/screenshot/api";
import { colorAt } from "../../features/screenshot/picture";
import { newMosaics, redactionRects } from "../../features/screenshot/redact";
import { composeArea } from "../../features/screenshot/drawAnnotations";
import { HANDLES, handleCursor, handlePosition, hitTest, isSelection, pixelAt, pixelScale, toCss } from "../../features/screenshot/selection";
import { fullWindowAt, layersAt, layersKey, stepLayer } from "../../features/screenshot/targets";
import { isMacOS } from "../../lib/platform";
import { loadSettings } from "../../lib/settings/storage";
import { autoAfterSelect, saveTargetOf } from "../../features/screenshot/settings";
import { saveLastRegion } from "../../features/screenshot/lastRegion";
import { beautifyHeader, loadBeautify, saveBeautify, type BeautifyStyle } from "../../features/screenshot/beautify";
import { loadScreenshotSettings } from "../../features/screenshot/storage";
import { attachWindowHostServices } from "../../features/plugin-kernel/hostServicesProxy";
import { useErrorText, useTranslation } from "../../i18n";
import { AnnotationLayer } from "./AnnotationLayer";
import { AnnotationSelectionBox } from "./AnnotationSelectionBox";
import { AnnotationTextInput } from "./AnnotationTextInput";
import { IconButtonTooltip } from "../../components/IconButtonTooltip";
import { LongShotBar } from "./LongShotBar";
import { MeasureLayer } from "./MeasureLayer";
import { ScreenshotToolbar } from "./ScreenshotToolbar";
import { ShortcutPanel } from "./ShortcutPanel";
import { useLongShot } from "./useLongShot";
import { useShortcutPanel } from "./useShortcutPanel";
import { useAnnotations } from "./useAnnotations";
import { useAnnotationSelect } from "./useAnnotationSelect";
import { useMeasure } from "./useMeasure";
import { useScreenshotFrame } from "./useScreenshotFrame";
import { GRAB, useSelection } from "./useSelection";
import { useTargets } from "./useTargets";
import { useQrCodes } from "./useQrCodes";
import { useOverlayKeys } from "./useOverlayKeys";
import { useUnsavedEscape } from "./useUnsavedEscape";
import { useOverlayPointer } from "./useOverlayPointer";
import { useViewSize } from "./useViewSize";
import { SelectionGuides } from "./SelectionGuides";
import { SelectionSize } from "./SelectionSize";
import { useInPlaceTranslation } from "./useInPlaceTranslation";
import "./ScreenshotOverlay.css";

export function ScreenshotOverlay() {
  const t = useTranslation().screenshot;
  const errorText = useErrorText();
  useEffect(() => attachWindowHostServices("screenshot"), []);
  const { session, ready, picture, canvasRef } = useScreenshotFrame();
  const drawn = picture !== null;
  const view = useViewSize();
  const bounds = session && ready ? { width: session.width, height: session.height } : null;
  const scale = bounds ? pixelScale(bounds, view) : 1;
  const { selection, setSelection, fromTarget, pointer, dragging, hovered, onPointerDown, onPointerMove, onPointerUp, onPointerLeave } = useSelection(session, bounds, scale);
  const [notice, setNotice] = useState<string | null>(null);
  const [leaving, setLeaving] = useState(false);
  const [gif, setGif] = useState(false);
  const [windowShadow, setWindowShadow] = useState(false);
  const [beautify, setBeautify] = useState(loadBeautify);
  const targets = useTargets(ready ? session?.id ?? null : null);
  const [level, setLevel] = useState({ key: "", value: 0 });
  const sessionId = session?.id;
  const guides = useMemo(() => (sessionId === undefined ? false : loadSettings().screenshotGuides), [sessionId]);
  const sessionMode = session?.mode;
  const autoAfter = useMemo(() => (sessionId === undefined ? null : autoAfterSelect(sessionMode, loadScreenshotSettings())), [sessionId, sessionMode]);
  const annotations = useAnnotations(sessionId, scale);
  const select = useAnnotationSelect(annotations, scale);
  const long = useLongShot(sessionId, t.saveFolderName);
  const sheet = useShortcutPanel(sessionId, !!annotations.editing);

  const pixel = pointer && bounds ? pixelAt(pointer, bounds) : null;
  const color = pixel && picture ? colorAt(picture, pixel) : null;
  const measure = useMeasure(picture, pixel, ready && !leaving && !long.active && !annotations.editing && !dragging && !annotations.drafting);
  const chosen = selection && isSelection(selection) ? selection : null;
  const selectedWindow = chosen && fromTarget ? fullWindowAt(targets, chosen) : null;
  const choosing = chosen === null;
  const layers = choosing && pixel && bounds ? layersAt(targets, pixel, bounds) : [];
  const key = layersKey(layers);
  const qrCodes = useQrCodes(chosen, !dragging && !quickAction(session?.mode) && !autoAfter && !leaving && !long.active);
  const target = layers[Math.min(level.key === key ? level.value : 0, layers.length - 1)] ?? null;
  useEffect(() => {
    hovered.current = target;
  });

  const { reset: resetAnnotations } = annotations;
  useEffect(() => {
    if (choosing) resetAnnotations();
  }, [choosing, resetAnnotations]);

  const { items } = annotations;
  const finishing = useRef<number | null>(null);
  const finish = useCallback((action: ScreenshotAction, alsoCopy = false) => {
    const picture = canvasRef.current;
    if (leaving || !session || finishing.current === session.id || !chosen || !picture || (items.length > 0 && !drawn)) return;
    const area = annotationArea(items, chosen);
    const image = area ? composeArea(picture, area, chosen, items) : null;
    const patch = area && image ? { at: area, image } : null;
    const shadowId = selectedWindow !== null && windowShadow && (action === "copy" || action === "save" || action === "pin") ? selectedWindow : undefined;
    const look = action === "copy" || action === "save" || action === "pin" ? beautifyHeader(beautify) ?? undefined : undefined;
    const save = action === "save" ? { ...saveTargetOf(loadScreenshotSettings(), t.saveFolderName), windowShadow: shadowId, alsoCopy, beautify: look }
      : action === "record" ? { folderName: t.recordFolderName, record: { ...loadScreenshotSettings().record, format: gif ? "gif" as const : "mp4" as const } }
      : { windowShadow: shadowId, beautify: look };
    saveLastRegion({ window: overlayLabel(), width: session.width, height: session.height, rect: chosen });
    if (action === "pin") setLeaving(true);
    finishing.current = session.id;
    finishScreenshot(chosen, patch, action, save)
      .catch((error: unknown) => {
        if (finishing.current !== session.id) return;
        setLeaving(false);
        setNotice(errorText(error));
      })
      .finally(() => {
        if (finishing.current === session.id) finishing.current = null;
      });
  }, [leaving, chosen, items, drawn, canvasRef, errorText, gif, selectedWindow, windowShadow, beautify, session, t]);
  const changeBeautify = useCallback((style: BeautifyStyle) => {
    setBeautify(style);
    saveBeautify(style);
  }, []);
  const copy = useCallback(() => finish("copy"), [finish]);
  const { addMany } = annotations;
  const redact = useCallback(() => {
    if (!chosen) return;
    setNotice(t.redacting);
    findScreenshotWords(chosen)
      .then((lines) => {
        const added = newMosaics(redactionRects(Array.isArray(lines) ? lines : [], chosen), items);
        addMany(added);
        setNotice(added.length > 0 ? t.redacted(added.length) : t.nothingToRedact);
      })
      .catch((error: unknown) => setNotice(errorText(error)));
  }, [chosen, items, addMany, errorText, t]);
  const inPlace = useInPlaceTranslation(`${sessionId}:${chosen ? "chosen" : "none"}`, items, {
    readWords: () => (chosen ? findScreenshotWords(chosen) : Promise.resolve([])),
    picture: () => picture,
    add: addMany,
    remove: annotations.removeMany,
    notify: setNotice,
    errorText,
    words: { translating: t.inPlace.translating, nothing: t.inPlace.nothing, notConfigured: t.inPlace.notConfigured, partial: t.inPlace.partial },
  });

  const quickMode = quickAction(session?.mode);
  const quick = quickMode !== null || autoAfter !== null;
  const doneFor = useRef<number | null>(null);
  useEffect(() => {
    if ((!quickMode && !autoAfter) || !chosen || dragging || sessionId === undefined || doneFor.current === sessionId) return;
    doneFor.current = sessionId;
    if (quickMode) finish(quickMode);
    else finish(autoAfter === "copy" ? "copy" : "save", autoAfter === "both");
  }, [quickMode, autoAfter, chosen, dragging, sessionId, finish]);

  const cancel = useCallback(async () => {
    if (sessionId !== undefined) await cancelScreenshot(sessionId);
  }, [sessionId]);
  const { asking: askingToQuit, confirmQuit } = useUnsavedEscape(sessionId, long.active, items.length > 0 || annotations.drafting || annotations.editing !== null);
  const quitPrompt = askingToQuit && !leaving && !long.active;
  useOverlayKeys({ annotations, cancel, select, chosen, color, confirmQuit, copy, finish, longActive: long.active, quickMode: quickMode ?? (autoAfter ? "copy" : null), ready, session, setSelection, setGif, setNotice, t });

  useEffect(() => {
    setNotice(null);
    setLeaving(false);
    setWindowShadow(false);
    setBeautify(loadBeautify());
    setGif(loadScreenshotSettings().record.format === "gif");
  }, [sessionId]);

  const { at, handlePointerDown, handlePointerMove, handlePointerUp, handlePointerLeave } = useOverlayPointer({
    scale, bounds, chosen, leaving, measure, annotations, select, selection: { dragging, onPointerDown, onPointerMove, onPointerUp, onPointerLeave },
  });

  const onContextMenu = (event: React.MouseEvent) => {
    event.preventDefault();
    if (annotations.editing) return;
    if (select.selected) select.clear();
    else if (annotations.tool) annotations.clearTool();
    else if (selection) setSelection(null);
    else if (long.active) long.end("cancel");
    else void cancel();
  };

  const onWheel = (event: React.WheelEvent) => {
    if (layers.length > 1) setLevel({ key, value: stepLayer(level.key === key ? level.value : 0, event.deltaY, layers.length) });
  };

  const area = selection ? toCss(selection, scale) : null;
  const outline = !selection && !dragging && target ? toCss(target, scale) : null;
  const grabbed = selection && pointer && !dragging ? hitTest(selection, pointer, GRAB * scale) : null;
  const drawingCursor = annotations.tool === "text" ? "text" : "crosshair";
  const picking = !annotations.tool && !measure.active && chosen && pointer && !dragging ? select.hover(pointer, grabbed === "inside") : null;
  const cursor = measure.active ? "crosshair" : picking ?? (annotations.tool && grabbed === "inside" ? drawingCursor
    : dragging === "move" || grabbed === "inside" ? "move" : grabbed ? handleCursor(grabbed) : "crosshair");
  const editingItem = annotations.editing?.item;
  const cssPointer = pointer ? { x: pointer.x / scale, y: pointer.y / scale } : null;
  const shown = selection ?? target;
  const lines = [pixel ? `${pixel.x}, ${pixel.y}` : "", shown ? `${shown.width} × ${shown.height}` : "", t.copyColorHint, t.measureHint].filter(Boolean);

  return (
    <div
      className={`screenshot-overlay${long.active ? " screenshot-overlay--long" : ""}`}
      style={{ cursor }}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerLeave={handlePointerLeave}
      onWheel={onWheel}
      onDoubleClick={(event) => {
        if (annotations.tool || measure.active || grabbed !== "inside") return;
        const hit = annotationAt(annotations.items, at(event), 4 * scale);
        if (hit?.kind === "text") annotations.editText(hit);
        else copy();
      }}
      onContextMenu={onContextMenu}
    >
      <IconButtonTooltip scope=".screenshot-overlay" />
      <canvas ref={canvasRef} className="screenshot-overlay__picture" />
      {bounds && !long.active && <AnnotationLayer picture={canvasRef} bounds={bounds} items={editingItem ? select.items.filter((item) => item !== editingItem) : select.items} draft={annotations.draft} selection={chosen} />}
      {long.active && !long.mine ? (
        <div className="screenshot-overlay__dim" />
      ) : long.mine && area ? (
        <div className="screenshot-overlay__selection screenshot-overlay__selection--long" style={{ left: area.x, top: area.y, width: area.width, height: area.height }}>
          <span className={`screenshot-overlay__size${area.y < 28 ? " screenshot-overlay__size--inside" : ""}`}>
            {long.horizontal ? t.long.size(long.progress?.height ?? selection?.width ?? 0, selection?.height ?? 0) : t.long.size(selection?.width ?? 0, long.progress?.height ?? selection?.height ?? 0)}
          </span>
        </div>
      ) : area ? (
        <div className="screenshot-overlay__selection" style={{ left: area.x, top: area.y, width: area.width, height: area.height }}>
          {!dragging && !annotations.drafting && !select.dragging && !leaving && HANDLES.map((handle) => {
            const spot = handlePosition({ x: 0, y: 0, width: area.width, height: area.height }, handle);
            return <span key={handle} className="screenshot-overlay__handle" style={{ left: spot.x, top: spot.y }} />;
          })}
          {selection && <SelectionSize selection={selection} bounds={bounds} inside={area.y < 28} onResize={setSelection} />}
        </div>
      ) : outline && target ? (
        <div className="screenshot-overlay__target" style={{ left: outline.x, top: outline.y, width: outline.width, height: outline.height }}>
          <span className={`screenshot-overlay__size${outline.y < 28 ? " screenshot-overlay__size--inside" : ""}`}>
            {target.width} × {target.height}
          </span>
        </div>
      ) : (
        ready && <div key={sessionId} className="screenshot-overlay__dim" />
      )}
      {!area && !quitPrompt && !notice && !long.active && ready && session?.underPointer && <div className="screenshot-overlay__hint">{quickMode === "record" && gif ? t.recordGifHint : quickMode ? t.quickHints[quickMode] : session?.mode === "last" ? t.lastMissingHint : autoAfter ? t.afterHints[autoAfter] : t.selectHint}</div>}
      {long.mine && area && <LongShotBar area={area} view={view} long={long} />}
      {select.selected && !leaving && !long.active && select.selected !== editingItem && <AnnotationSelectionBox item={select.selected} scale={scale} showHandles={!select.dragging} />}
      {area && chosen && !dragging && !annotations.drafting && !select.dragging && !quick && !leaving && !long.active && (
        <ScreenshotToolbar area={area} view={view} annotations={annotations} select={select} notice={notice} onCancel={() => void cancel().catch((error: unknown) => console.error("Failed to cancel screenshot", error))} onFinish={finish} onRedact={redact} inPlace={inPlace} qrCodes={qrCodes} sheetOpen={sheet.state === "open"} onSheet={sheet.toggle}
          canWindowShadow={selectedWindow !== null} windowShadow={windowShadow} onToggleWindowShadow={() => setWindowShadow((value) => !value)} picture={canvasRef} selection={chosen}
          beautify={beautify} onBeautify={changeBeautify}
          onCopyText={(text) => void navigator.clipboard.writeText(text).then(() => setNotice(t.qr.copied)).catch((error: unknown) => setNotice(errorText(error)))}
          onOpenLink={(url) => void openScreenshotLink(url).then(cancel).catch((error: unknown) => setNotice(errorText(error)))} />
      )}
      {annotations.editing && (
        <AnnotationTextInput
          key={`${annotations.editing.at.x},${annotations.editing.at.y}`}
          at={{ x: annotations.editing.at.x / scale, y: annotations.editing.at.y / scale }}
          initial={editingItem?.text}
          color={editingItem?.color ?? annotations.style.color}
          size={editingItem ? editingItem.size / scale : textSize(annotations.style.level, 1)}
          placeholder={t.textPlaceholder}
          onCommit={annotations.commitText}
          onCancel={annotations.cancelText}
        />
      )}
      {quitPrompt && <div className="screenshot-overlay__hint screenshot-overlay__hint--quit" data-screenshot-quit-prompt>{t.escapeConfirm(isMacOS ? "⌘S" : "Ctrl+S")}</div>}
      {(!area || quick) && !quitPrompt && notice && <div className="screenshot-overlay__hint">{notice}</div>}
      {guides && (
        <SelectionGuides
          pointer={!leaving && !long.active && ready && cssPointer && (choosing || dragging === "draw" || dragging === "resize") ? cssPointer : null}
          area={area && !leaving ? area : null}
        />
      )}
      {ready && !leaving && !long.active && <ShortcutPanel sessionId={sessionId} phase={quickMode === "record" ? "record" : chosen && !quick ? "edit" : "pick"} pointer={cssPointer} startsHere={!!session?.underPointer} area={area} panel={sheet} view={view} />}
      {measure.active && pixel && <MeasureLayer edges={measure.edges} from={measure.from} to={pixel} scale={scale} />}
      {drawn && pixel && cssPointer && color && dragging !== "move" && !annotations.tool && !leaving && !long.active && (
        <Magnifier picture={canvasRef.current} pixel={pixel} pointer={cssPointer} view={view} color={color} lines={lines} />
      )}
    </div>
  );
}
