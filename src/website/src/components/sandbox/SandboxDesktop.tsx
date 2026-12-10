import { Apple, Monitor, Pin, X, ScanText } from "lucide-react";
import { BRAND_ICONS } from "../../data/siteData";
import type { StagedFile } from "./sandboxTypes";

export type OsMode = "macos" | "windows";
export type IslandState = "expanded" | "collapsed" | "popup";

const DESKTOP_FILES: StagedFile[] = [
  { id: "df-1", name: "fuyu-v3-spec.fig", size: "14.2 MB", kind: "FIG" },
  { id: "df-2", name: "orbit-demo.mp4", size: "8.6 MB", kind: "MP4" },
  { id: "df-3", name: "weather.fuyu", size: "312 KB", kind: "PKG" },
];

interface DesktopFloorProps {
  zh: boolean;
  pinnedShot: boolean;
  onStageFile: (file: StagedFile) => void;
  onClosePin: () => void;
}

export function DesktopFloor({ zh, pinnedShot, onStageFile, onClosePin }: DesktopFloorProps) {
  return (
    <div className="desktop-workspace-floor">
      <div className="desktop-drag-files">
        <div className="df-row">
          {DESKTOP_FILES.map((file) => (
            <div
              key={file.id}
              draggable
              className="df-icon-card"
              title={zh ? "拖拽或点击暂存到上方小岛" : "Drag or click to stage in island"}
              onDragStart={(e) => {
                e.dataTransfer.setData("application/x-fuyu-file", JSON.stringify(file));
              }}
              onClick={() => onStageFile(file)}
            >
              <span className="df-badge mono">{file.kind}</span>
              <strong>{file.name}</strong>
              <span className="mono">{file.size}</span>
            </div>
          ))}
        </div>
      </div>

      {pinnedShot && (
        <div className="desktop-pinned-shot">
          <div className="dps-head mono">
            <span><ScanText size={12} /> PIN · OCR</span>
            <button type="button" onClick={onClosePin} aria-label="Close pin">
              <X size={12} />
            </button>
          </div>
          <pre className="mono">{`npm create fuyu-plugin@latest
# 屏幕透明阴影贴图 · 支持实时 OCR 识字`}</pre>
        </div>
      )}
    </div>
  );
}

export function DesktopTray({ osMode, airpodsPct }: { osMode: OsMode; airpodsPct: number }) {
  if (osMode === "macos") {
    return (
      <div className="macos-dock" aria-hidden="true">
        <img src={BRAND_ICONS.cursor} alt="" />
        <img src={BRAND_ICONS.claude} alt="" />
        <img src={BRAND_ICONS.wechat} alt="" />
        <img src={BRAND_ICONS.qq} alt="" />
        <img src={BRAND_ICONS.telegram} alt="" />
        <img src={BRAND_ICONS.discord} alt="" />
      </div>
    );
  }
  return (
    <div className="win11-taskbar mono" aria-hidden="true">
      <div className="win-tb-center">
        <span className="win-start">⊞</span>
        <img src={BRAND_ICONS.cursor} alt="" />
        <img src={BRAND_ICONS.claude} alt="" />
        <img src={BRAND_ICONS.wechat} alt="" />
        <img src={BRAND_ICONS.qq} alt="" />
      </div>
      <div className="win-tb-tray">
        <span>中</span>
        <span>Wi-Fi</span>
        <span>{airpodsPct}%</span>
        <span>10:24</span>
      </div>
    </div>
  );
}

interface StudioDockControlsProps {
  zh: boolean;
  osMode: OsMode;
  islandState: IslandState;
  pinnedShot: boolean;
  onPickOs: (mode: OsMode) => void;
  onCollapse: () => void;
  onExpand: () => void;
  onPopup: () => void;
  onTogglePin: () => void;
}

export function StudioDockControls({
  zh,
  osMode,
  islandState,
  pinnedShot,
  onPickOs,
  onCollapse,
  onExpand,
  onPopup,
  onTogglePin,
}: StudioDockControlsProps) {
  return (
    <div className="studio-dock-controls">
      <div className="sd-group">
        <button type="button" className={osMode === "macos" ? "active" : ""} onClick={() => onPickOs("macos")}>
          <Apple size={13} /> macOS 15
        </button>
        <button type="button" className={osMode === "windows" ? "active" : ""} onClick={() => onPickOs("windows")}>
          <Monitor size={13} /> Windows 11
        </button>
      </div>

      <span className="sd-divider" />

      <div className="sd-group">
        <button type="button" className={islandState === "collapsed" ? "active" : ""} onClick={onCollapse}>
          {zh ? "收起条" : "Collapsed"}
        </button>
        <button type="button" className={islandState === "expanded" ? "active" : ""} onClick={onExpand}>
          {zh ? "展开态" : "Expanded"}
        </button>
        <button type="button" className={islandState === "popup" ? "active" : ""} onClick={onPopup}>
          {zh ? "新消息弹窗" : "Message Pop"}
        </button>
      </div>

      <span className="sd-divider" />

      <button type="button" className={`sd-pin-btn ${pinnedShot ? "active" : ""}`} onClick={onTogglePin}>
        <Pin size={12} /> {zh ? "截图贴图" : "Pin Shot"}
      </button>

      <span className="sd-hint">
        {zh ? "点击小岛图标自由切换功能，或拖放文件至岛上" : "Click icons inside the island or drag files onto it"}
      </span>
    </div>
  );
}
