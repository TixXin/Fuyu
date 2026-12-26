import { useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { AppWindow, Check, Sparkles, Download, EyeOff, Keyboard, Languages, MessageCircleQuestionMark, Pin, QrCode, Redo2, ScanText, SquareBottomDashedScissors, Trash2, Undo2, Video, X } from "lucide-react";
import type { ScreenshotAction, ScreenshotQrCode } from "../../features/screenshot/api";
import { ANNOTATION_COLORS, ANNOTATION_TOOLS, STROKE_LEVELS, TOOL_KEYS, toolStyles } from "../../features/screenshot/annotations";
import type { PixelRect, Size } from "../../features/screenshot/selection";
import { TOOL_ICONS } from "../../features/screenshot/annotationToolIcons";
import { useTranslation } from "../../i18n";
import type { Annotations } from "./useAnnotations";
import type { InPlaceState } from "./useInPlaceTranslation";
import type { AnnotationSelect } from "./useAnnotationSelect";
import { QrCodePanel } from "./QrCodePanel";
import { AnnotationStyleExtras } from "./AnnotationStyleExtras";
import { ScreenshotAskPanel } from "./ScreenshotAskPanel";
import { BeautifyPanel } from "./BeautifyPanel";
import type { BeautifyStyle } from "../../features/screenshot/beautify";
import { loadScreenshotSettings } from "../../features/screenshot/storage";
import "./ScreenshotToolbar.css";
import { isMacOS } from "../../lib/platform";

const ONE_ROW = 48;
const TWO_ROWS = 88;
const EDGE = 4;

function ToolButton({ label, active, disabled, extra, onClick, children }: { label: string; active?: boolean; disabled?: boolean; extra?: string; onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      className={`screenshot-overlay__button${active ? " screenshot-overlay__button--active" : ""}${extra ? ` ${extra}` : ""}`}
      aria-label={label}
      aria-pressed={active}
      title={label}
      disabled={disabled}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

export function ScreenshotToolbar({
  area,
  view,
  annotations,
  select,
  notice,
  qrCodes,
  onCancel,
  onFinish,
  onRedact,
  inPlace,
  onCopyText,
  onOpenLink,
  sheetOpen,
  onSheet,
  canWindowShadow,
  windowShadow,
  onToggleWindowShadow,
  picture,
  selection,
  beautify,
  onBeautify,
}: {
  area: PixelRect;
  view: Size;
  annotations: Annotations;
  select: AnnotationSelect;
  notice: string | null;
  qrCodes: readonly ScreenshotQrCode[];
  onCancel: () => void;
  onFinish: (action: ScreenshotAction) => void;
  onRedact: () => void;
  inPlace: { state: InPlaceState; toggle: () => void };
  onCopyText: (text: string) => void;
  onOpenLink: (url: string) => void;
  sheetOpen: boolean;
  onSheet: () => void;
  canWindowShadow: boolean;
  windowShadow: boolean;
  onToggleWindowShadow: () => void;
  picture: RefObject<HTMLCanvasElement | null>;
  selection: PixelRect;
  beautify: BeautifyStyle;
  onBeautify: (style: BeautifyStyle) => void;
}) {
  const t = useTranslation().screenshot;
  const box = useRef<HTMLDivElement>(null);
  const noticeBox = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [noticeSpace, setNoticeSpace] = useState(0);
  const [qrOpen, setQrOpen] = useState(false);
  const [asking, setAsking] = useState(false);
  const [beautifying, setBeautifying] = useState(false);
  const askable = useMemo(() => loadScreenshotSettings().askAi, []);
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    setWidth(element.offsetWidth);
    const observer = new ResizeObserver(() => setWidth(element.offsetWidth));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    const height = noticeBox.current?.offsetHeight ?? 0;
    setNoticeSpace(height > 0 ? height + EDGE : 0);
  }, [notice, width]);
  const left = Math.min(Math.max(EDGE, area.x + area.width - width), Math.max(EDGE, view.width - width - EDGE));
  const picked = select.selected;
  const parts = picked ? toolStyles(picked.kind) : annotations.tool ? toolStyles(annotations.tool) : { color: false, level: false, fill: false, box: false };
  const styling = picked !== null || parts.color || parts.level;
  const space = (styling ? TWO_ROWS : ONE_ROW) + noticeSpace;
  const activeColor = picked ? picked.color : annotations.style.color;
  const activeLevel = picked ? select.level : annotations.style.level;
  const place = area.y + area.height + space <= view.height ? { top: area.y + area.height + 8 }
    : area.y >= space ? { bottom: view.height - area.y + 8 }
    : { bottom: view.height - area.y - area.height + 8 };
  const barTop = place.top ?? view.height - (place.bottom ?? 0) - space;

  return (
    <>
      <div
        ref={box}
        className="screenshot-overlay__toolbar"
        style={{ left, ...place }}
        role="toolbar"
        aria-label={t.toolbar}
        onPointerDown={(event) => event.stopPropagation()}
        onPointerUp={(event) => event.stopPropagation()}
        onDoubleClick={(event) => event.stopPropagation()}
        onContextMenu={(event) => event.stopPropagation()}
      >
        <div className="screenshot-overlay__toolbar-row">
          {ANNOTATION_TOOLS.map((tool) => {
            const Icon = TOOL_ICONS[tool];
            return (
              <ToolButton key={tool} label={t.toolWithKey(t.tools[tool], TOOL_KEYS[tool])} active={annotations.tool === tool} onClick={() => {
                select.clear();
                annotations.chooseTool(tool);
              }}>
                <Icon size={18} />
              </ToolButton>
            );
          })}
          <span className="screenshot-overlay__separator" />
          <ToolButton label={isMacOS ? t.undoMac : t.undo} disabled={!annotations.canUndo} onClick={annotations.undo}>
            <Undo2 size={18} />
          </ToolButton>
          <ToolButton label={isMacOS ? t.redoMac : t.redo} disabled={!annotations.canRedo} onClick={annotations.redo}>
            <Redo2 size={18} />
          </ToolButton>
          <span className="screenshot-overlay__separator" />
          <ToolButton label={t.longShot} onClick={() => onFinish("long")}>
            <SquareBottomDashedScissors size={18} />
          </ToolButton>
          <ToolButton label={t.recordArea} onClick={() => onFinish("record")}>
            <Video size={18} />
          </ToolButton>
          <ToolButton label={t.redact} onClick={onRedact}>
            <EyeOff size={18} />
          </ToolButton>
          <ToolButton label={t.readText} onClick={() => onFinish("text")}>
            <ScanText size={18} />
          </ToolButton>
          <ToolButton label={t.inPlace.labels[inPlace.state]} active={inPlace.state === "shown" ? true : undefined} disabled={inPlace.state === "busy"} onClick={inPlace.toggle}>
            <Languages size={18} />
          </ToolButton>
          {askable && (
            <ToolButton label={t.ask.button} active={asking} extra="screenshot-overlay__ask-toggle" onClick={() => setAsking((open) => !open)}>
              <MessageCircleQuestionMark size={18} />
            </ToolButton>
          )}
          {qrCodes.length > 0 && (
            <ToolButton label={t.qr.button(qrCodes.length)} active={qrOpen} onClick={() => setQrOpen((open) => !open)}>
              <QrCode size={18} />
            </ToolButton>
          )}
          {canWindowShadow && (
            <ToolButton label={t.windowShadow} active={windowShadow} extra="screenshot-overlay__shadow-toggle" onClick={onToggleWindowShadow}>
              <AppWindow size={18} />
            </ToolButton>
          )}
          <ToolButton label={t.beautify.button} active={beautifying || beautify.enabled ? true : undefined} extra="screenshot-overlay__beautify-toggle" onClick={() => setBeautifying((open) => !open)}>
            <Sparkles size={18} />
          </ToolButton>
          <ToolButton label={t.pin} onClick={() => onFinish("pin")}>
            <Pin size={18} />
          </ToolButton>
          <ToolButton label={isMacOS ? t.saveMac : t.save} onClick={() => onFinish("save")}>
            <Download size={18} />
          </ToolButton>
          <ToolButton label={t.showKeys} active={sheetOpen} extra="screenshot-overlay__sheet-toggle" onClick={onSheet}>
            <Keyboard size={18} />
          </ToolButton>
          <ToolButton label={t.cancel} onClick={onCancel}>
            <X size={18} />
          </ToolButton>
          <button type="button" className="screenshot-overlay__button screenshot-overlay__button--primary" aria-label={t.copy} title={t.copy} onClick={() => onFinish("copy")}>
            <Check size={18} />
          </button>
        </div>
        {styling && (
          <div className="screenshot-overlay__toolbar-row">
            {parts.level && STROKE_LEVELS.map((level) => (
              <ToolButton key={level} label={t.sizes[level]} active={activeLevel === level} onClick={() => (picked ? select.restyle({ level }) : annotations.setLevel(level))}>
                <span className="screenshot-overlay__size-dot" style={{ width: 4 + level * 4, height: 4 + level * 4 }} />
              </ToolButton>
            ))}
            {parts.level && parts.color && <span className="screenshot-overlay__separator" />}
            {parts.color && ANNOTATION_COLORS.map((color) => (
              <button
                key={color}
                type="button"
                className={`screenshot-overlay__swatch${activeColor === color ? " screenshot-overlay__swatch--active" : ""}`}
                style={{ background: color }}
                aria-label={t.color(color)}
                aria-pressed={activeColor === color}
                title={color}
                onClick={() => (picked ? select.restyle({ color }) : annotations.setColor(color))}
              />
            ))}
            <AnnotationStyleExtras annotations={annotations} select={select} parts={parts} activeColor={activeColor} prefix="screenshot-overlay" buttonClass="screenshot-overlay__button" iconSize={18} />
            {picked && (
              <>
                {(parts.level || parts.color) && <span className="screenshot-overlay__separator" />}
                <ToolButton label={t.deleteAnnotation} onClick={select.remove}>
                  <Trash2 size={18} />
                </ToolButton>
              </>
            )}
          </div>
        )}
        {beautifying && <BeautifyPanel style={beautify} onChange={onBeautify} picture={picture} selection={selection} windowShadow={canWindowShadow && windowShadow} />}
        {qrOpen && qrCodes.length > 0 && <QrCodePanel codes={qrCodes} onCopy={onCopyText} onOpen={onOpenLink} />}
        {notice && <div ref={noticeBox} className="screenshot-overlay__notice" title={notice}>{notice}</div>}
      </div>
      {askable && asking && <ScreenshotAskPanel area={area} view={view} avoid={{ left, top: barTop, right: left + width, bottom: barTop + space }} picture={picture} selection={selection} items={annotations.items} onClose={() => setAsking(false)} onEndScreenshot={onCancel} />}
    </>
  );
}
