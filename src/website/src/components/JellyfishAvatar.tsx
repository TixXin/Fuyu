import { useEffect, useRef, useState } from "react";
import { JELLY_MOOD_META, type JellyMood, type JellyStyle } from "../data/siteData";
import "./JellyfishAvatar.css";

interface JellyfishAvatarProps {
  mood?: JellyMood;
  styleMode?: JellyStyle;
  size?: number;
  trackCursor?: boolean;
  interactive?: boolean;
  onPoke?: () => void;
}

const GRID_M = [
  ".....#######.....",
  "...##HH#######...",
  "..##H##########..",
  ".###############.",
  ".###############.",
  "####E#######E####",
  "####E#######E####",
  "##CC#########CC##",
  ".###############.",
  ".LLL.LLL.LLL.LLL.",
  ".LLL.LLL.LLL.LLL.",
  "..L...L...L...L..",
];

const GRID_S = [
  "..#######..",
  ".##H######.",
  "###E###E###",
  "###E###E###",
  "#C#######C#",
  ".#########.",
  "..L.L.L.L..",
  "..L.L.L.L..",
];

function renderPixelGrid(styleMode: Exclude<JellyStyle, "vector">, fill: string, size: number, height: number) {
  const rows = styleMode === "chunky" ? GRID_S : GRID_M;
  const gw = rows[0].length;
  const gh = rows.length;
  const pad = styleMode === "sticker" || styleMode === "neon" ? 1 : 0;
  const isSolid = (x: number, y: number) => {
    if (y < 0 || y >= gh || x < 0 || x >= gw) return false;
    return rows[y][x] !== ".";
  };

  const rects: Array<{ key: string; x: number; y: number; color: string; opacity: number }> = [];

  if (styleMode === "sticker" || styleMode === "neon") {
    for (let y = -1; y <= gh; y += 1) {
      for (let x = -1; x <= gw; x += 1) {
        if (isSolid(x, y)) continue;
        const near = isSolid(x - 1, y) || isSolid(x + 1, y) || isSolid(x, y - 1) || isSolid(x, y + 1);
        if (!near) continue;
        rects.push({
          key: `o-${x}-${y}`,
          x: x + pad,
          y: y + pad,
          color: styleMode === "neon" ? fill : "#07101c",
          opacity: styleMode === "neon" ? 0.34 : 0.92,
        });
      }
    }
  }

  for (let y = 0; y < gh; y += 1) {
    for (let x = 0; x < gw; x += 1) {
      const ch = rows[y][x];
      if (ch === ".") continue;
      const onEdge = !isSolid(x - 1, y) || !isSolid(x + 1, y) || !isSolid(x, y - 1) || !isSolid(x, y + 1);

      if (styleMode === "neon") {
        if (ch === "E") {
          rects.push({ key: `p-${x}-${y}`, x: x + pad, y: y + pad, color: fill, opacity: 1 });
        } else if (onEdge) {
          rects.push({ key: `p-${x}-${y}`, x: x + pad, y: y + pad, color: fill, opacity: 0.96 });
        } else {
          rects.push({ key: `p-${x}-${y}`, x: x + pad, y: y + pad, color: fill, opacity: 0.22 });
        }
        continue;
      }

      if (styleMode === "mono") {
        if (ch === "E") continue;
        rects.push({ key: `p-${x}-${y}`, x: x + pad, y: y + pad, color: fill, opacity: ch === "L" ? 0.86 : 1 });
        continue;
      }

      let color = fill;
      let opacity = 1;
      if (ch === "H") {
        color = "#FFFFFF";
        opacity = 0.65;
      } else if (ch === "E") {
        color = "#12151f";
      } else if (ch === "C") {
        color = "#FF8FA0";
        opacity = 0.85;
      } else if (ch === "L") {
        opacity = styleMode === "fine" ? 0.78 : 0.84;
      } else if (styleMode === "fine" && (x + y) % 2 === 0 && y >= gh - 4) {
        opacity = 0.86;
      }
      rects.push({ key: `p-${x}-${y}`, x: x + pad, y: y + pad, color, opacity });
    }
  }

  return (
    <svg
      viewBox={`0 0 ${gw + pad * 2} ${gh + pad * 2}`}
      width={size}
      height={height}
      shapeRendering="crispEdges"
      className="jf-svg"
    >
      <g className="jf-body">
        {rects.map((r) => (
          <rect key={r.key} x={r.x} y={r.y} width="1" height="1" fill={r.color} opacity={r.opacity} />
        ))}
      </g>
    </svg>
  );
}

export function JellyfishAvatar({
  mood = "idle",
  styleMode = "vector",
  size = 44,
  trackCursor = true,
  interactive = false,
  onPoke,
}: JellyfishAvatarProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const [eyeOffset, setEyeOffset] = useState({ x: 0, y: 0 });
  const [poked, setPoked] = useState(false);

  useEffect(() => {
    if (!trackCursor || styleMode !== "vector") return;
    const handleMove = (e: MouseEvent) => {
      const el = hostRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      const cx = rect.left + rect.width / 2;
      const cy = rect.top + rect.height / 2;
      const dx = e.clientX - cx;
      const dy = e.clientY - cy;
      const dist = Math.hypot(dx, dy);
      if (dist < 18) {
        setEyeOffset({ x: 0, y: 0 });
        return;
      }
      const maxShift = 2.4;
      setEyeOffset({
        x: Math.max(-maxShift, Math.min(maxShift, (dx / Math.max(dist, 80)) * maxShift)),
        y: Math.max(-1.4, Math.min(1.4, (dy / Math.max(dist, 80)) * 1.4)),
      });
    };
    window.addEventListener("mousemove", handleMove, { passive: true });
    return () => window.removeEventListener("mousemove", handleMove);
  }, [trackCursor, styleMode]);

  const effectiveMood: JellyMood = poked ? "completed" : mood;
  const fill = JELLY_MOOD_META[effectiveMood].color;
  const height = Math.round((size * 48) / 64);

  const handleClick = () => {
    if (!interactive) return;
    setPoked(true);
    onPoke?.();
    window.setTimeout(() => setPoked(false), 1200);
  };

  return (
    <div
      ref={hostRef}
      className={`jf-wrap jf-mood-${effectiveMood} ${interactive ? "jf-interactive" : ""}`}
      style={{ width: size, height }}
      onClick={handleClick}
      role={interactive ? "button" : undefined}
      tabIndex={interactive ? 0 : undefined}
      aria-label={interactive ? "Fuyu Jellyfish" : undefined}
    >
      {styleMode !== "vector" ? (
        renderPixelGrid(styleMode, fill, size, height)
      ) : (
        <svg viewBox="0 0 64 48" width={size} height={height} className="jf-svg">
          <defs>
            <linearGradient id={`jf-shade-${effectiveMood}`} x1="0" y1="6" x2="0" y2="48" gradientUnits="userSpaceOnUse">
              <stop offset="0" stopColor="#FFFFFF" stopOpacity="0.48" />
              <stop offset="0.52" stopColor="#FFFFFF" stopOpacity="0" />
              <stop offset="1" stopColor="#000000" stopOpacity="0.18" />
            </linearGradient>
          </defs>
          <g className="jf-body">
            <g className="jf-lobes" fill={fill}>
              <circle className="jf-lobe jf-lobe-1" cx="18" cy="39" r="6.6" />
              <circle className="jf-lobe jf-lobe-2" cx="27.3" cy="39" r="6.6" />
              <circle className="jf-lobe jf-lobe-3" cx="36.7" cy="39" r="6.6" />
              <circle className="jf-lobe jf-lobe-4" cx="46" cy="39" r="6.6" />
            </g>
            <g className="jf-lobes-shade" fill={`url(#jf-shade-${effectiveMood})`}>
              <circle className="jf-lobe jf-lobe-1" cx="18" cy="39" r="6.6" />
              <circle className="jf-lobe jf-lobe-2" cx="27.3" cy="39" r="6.6" />
              <circle className="jf-lobe jf-lobe-3" cx="36.7" cy="39" r="6.6" />
              <circle className="jf-lobe jf-lobe-4" cx="46" cy="39" r="6.6" />
            </g>
            <g className="jf-head">
              <path
                d="M5 30.5C5 16 17 7 32 7S59 16 59 30.5c0 3-2.4 5.5-5.4 5.5H10.4C7.4 36 5 33.5 5 30.5Z"
                fill={fill}
              />
              <path
                d="M5 30.5C5 16 17 7 32 7S59 16 59 30.5c0 3-2.4 5.5-5.4 5.5H10.4C7.4 36 5 33.5 5 30.5Z"
                fill={`url(#jf-shade-${effectiveMood})`}
              />
              <ellipse cx="19" cy="14" rx="7.5" ry="3.4" transform="rotate(-26 19 14)" fill="#FFFFFF" opacity="0.6" />
              <circle cx="28.5" cy="10" r="1.5" fill="#FFFFFF" opacity="0.72" />
              <g fill="#FF8FA0" opacity="0.75">
                <ellipse cx="17.6" cy="31.5" rx="3.6" ry="2.2" />
                <ellipse cx="46.4" cy="31.5" rx="3.6" ry="2.2" />
              </g>
              <g
                className="jf-eyes"
                transform={`translate(${eyeOffset.x.toFixed(2)} ${eyeOffset.y.toFixed(2)})`}
              >
                {effectiveMood === "compacting" ? (
                  <>
                    <path d="M21 25L27 25" stroke="#1D1B22" strokeWidth="2.8" strokeLinecap="round" />
                    <path d="M37 25L43 25" stroke="#1D1B22" strokeWidth="2.8" strokeLinecap="round" />
                  </>
                ) : effectiveMood === "stale" ? (
                  <>
                    <circle cx="24" cy="25" r="2.2" fill="#1D1B22" />
                    <circle cx="40" cy="25" r="2.2" fill="#1D1B22" />
                  </>
                ) : (
                  <>
                    <ellipse cx="24" cy="25" rx="2.7" ry="3.9" fill="#1D1B22" />
                    <ellipse cx="40" cy="25" rx="2.7" ry="3.9" fill="#1D1B22" />
                    <circle cx="25" cy="23.4" r="0.95" fill="#FFFFFF" />
                    <circle cx="41" cy="23.4" r="0.95" fill="#FFFFFF" />
                  </>
                )}
              </g>
            </g>
          </g>
        </svg>
      )}
      {effectiveMood === "waiting" && <span className="jf-badge jf-badge-wait">!</span>}
      {effectiveMood === "completed" && <span className="jf-badge jf-badge-done">★</span>}
      {effectiveMood === "failed" && <span className="jf-badge jf-badge-fail">×</span>}
      {effectiveMood === "stale" && <span className="jf-badge jf-badge-stale">?</span>}
    </div>
  );
}

export function FuyuAppIcon({ size = 36 }: { size?: number }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" width={size} height={size} viewBox="0 0 64 64" aria-hidden="true">
      <defs>
        <clipPath id="fy-nav-tile">
          <rect x="1" y="1" width="62" height="62" rx="15" />
        </clipPath>
        <radialGradient id="fy-nav-g1" gradientUnits="userSpaceOnUse" cx="10" cy="58" r="34">
          <stop offset="0" stopColor="#00C2FF" stopOpacity="0.85" />
          <stop offset="1" stopColor="#00C2FF" stopOpacity="0" />
        </radialGradient>
        <radialGradient id="fy-nav-g2" gradientUnits="userSpaceOnUse" cx="52" cy="40" r="32">
          <stop offset="0" stopColor="#2D5BFF" stopOpacity="0.78" />
          <stop offset="1" stopColor="#2D5BFF" stopOpacity="0" />
        </radialGradient>
        <radialGradient id="fy-nav-g3" gradientUnits="userSpaceOnUse" cx="50" cy="2" r="28">
          <stop offset="0" stopColor="#7A3DFF" stopOpacity="0.62" />
          <stop offset="1" stopColor="#7A3DFF" stopOpacity="0" />
        </radialGradient>
        <radialGradient id="fy-nav-g4" gradientUnits="userSpaceOnUse" cx="2" cy="8" r="18">
          <stop offset="0" stopColor="#00FFC8" stopOpacity="0.34" />
          <stop offset="1" stopColor="#00FFC8" stopOpacity="0" />
        </radialGradient>
        <linearGradient id="fy-nav-body" gradientUnits="userSpaceOnUse" x1="0" y1="7" x2="0" y2="45">
          <stop offset="0" stopColor="#DFF6FF" />
          <stop offset="1" stopColor="#6CC4FF" />
        </linearGradient>
      </defs>
      <g clipPath="url(#fy-nav-tile)">
        <rect width="64" height="64" fill="#03101F" />
        <rect width="64" height="64" fill="url(#fy-nav-g1)" />
        <rect width="64" height="64" fill="url(#fy-nav-g2)" />
        <rect width="64" height="64" fill="url(#fy-nav-g3)" />
        <rect width="64" height="64" fill="url(#fy-nav-g4)" />
        <g transform="translate(4.5 9.4) scale(.86)">
          <path
            d="M5 30.5C5 16 17 7 32 7S59 16 59 30.5c0 3-2.4 5.5-5.4 5.5H51.88A6.6 6.6 0 0 1 41.35 43.68A6.6 6.6 0 0 1 32 43.63A6.6 6.6 0 0 1 22.65 43.68A6.6 6.6 0 0 1 12.12 36H10.4C7.4 36 5 33.5 5 30.5Z"
            fill="url(#fy-nav-body)"
          />
          <ellipse cx="20" cy="14" rx="7.5" ry="3.4" transform="rotate(-26 20 14)" fill="#FFFFFF" opacity="0.72" />
          <circle cx="29" cy="10.2" r="1.5" fill="#FFFFFF" opacity="0.82" />
          <ellipse cx="17.6" cy="31.5" rx="3.6" ry="2.2" fill="#FF7FA5" opacity="0.82" />
          <ellipse cx="46.4" cy="31.5" rx="3.6" ry="2.2" fill="#FF7FA5" opacity="0.82" />
          <ellipse cx="24" cy="25" rx="2.8" ry="4" fill="#0E2340" />
          <ellipse cx="40" cy="25" rx="2.8" ry="4" fill="#0E2340" />
          <circle cx="25" cy="23.3" r="0.95" fill="#FFFFFF" />
          <circle cx="41" cy="23.3" r="0.95" fill="#FFFFFF" />
        </g>
      </g>
      <rect x="1.4" y="1.4" width="61.2" height="61.2" rx="14.6" fill="none" stroke="#FFFFFF" strokeOpacity="0.22" strokeWidth="1" />
    </svg>
  );
}
