import { useWindowDragGesture } from "./useWindowDragGesture";
import "./IslandSideEdge.css";

type IslandSideHandleProps = {
  label: string;
  agentVisualState: string;
  pluginStatus?: string | null;
  statusBlink?: boolean;
  badge: boolean;
  onOpen: () => void;
  onWindowDragStart: () => void;
};

export function IslandSideHandle({ label, agentVisualState, pluginStatus = null, statusBlink = false, badge, onOpen, onWindowDragStart }: IslandSideHandleProps) {
  const { didDragRef, prepareWindowDrag, cancelWindowDrag } =
    useWindowDragGesture(false, onWindowDragStart);

  return (
    <div
      role="button"
      tabIndex={0}
      className="island__side-handle"
      aria-label={label}
      onPointerDown={prepareWindowDrag}
      onPointerUp={cancelWindowDrag}
      onPointerCancel={cancelWindowDrag}
      onClick={() => {
        if (!didDragRef.current) {
          onOpen();
        }
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onOpen();
        }
      }}
    >
      <span
        className={[
          "island__side-handle-dot",
          `island__pulse--agent-${agentVisualState}`,
          pluginStatus ? "island__pulse--plugin" : "",
          pluginStatus && statusBlink ? "island__pulse--plugin-blink" : "",
        ].filter(Boolean).join(" ")}
        data-status-source={pluginStatus ? "plugin" : undefined}
        aria-hidden="true"
      />
      {badge && <span className="island__side-handle-badge" aria-hidden="true" />}
    </div>
  );
}
