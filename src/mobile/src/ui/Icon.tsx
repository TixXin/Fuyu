import Svg, { Circle, Path, Rect } from "react-native-svg";

export type IconName = "scan" | "camera" | "gear" | "laptop" | "copy" | "right" | "lock" | "share" | "chat" | "shield" | "list" | "send" | "check" | "close" | "plus" | "trash" | "left" | "clip" | "image" | "search" | "music" | "volume" | "sun" | "timer" | "folder" | "zap" | "play" | "pause" | "prev" | "next" | "minus" | "cloud" | "box" | "monitor" | "stop" | "refresh" | "up" | "down" | "file" | "edit" | "term" | "mic" | "globe" | "bell" | "bellOff" | "info" | "star" | "starFilled" | "diff" | "branch";

function Shape({ name }: { name: IconName }) {
  switch (name) {
    case "scan":
      return (
        <>
          <Path d="M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2M14 14h3v3" />
          <Rect x={7} y={7} width={4} height={4} rx={0.5} />
          <Rect x={13} y={7} width={4} height={4} rx={0.5} />
          <Rect x={7} y={13} width={4} height={4} rx={0.5} />
        </>
      );
    case "camera":
      return (
        <>
          <Path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z" />
          <Circle cx={12} cy={13} r={3} />
        </>
      );
    case "gear":
      return (
        <>
          <Circle cx={12} cy={12} r={3} />
          <Path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
        </>
      );
    case "laptop":
      return (
        <>
          <Rect x={4} y={5} width={16} height={11} rx={1.5} />
          <Path d="M2 19h20" />
        </>
      );
    case "copy":
      return (
        <>
          <Rect x={9} y={9} width={13} height={13} rx={2} />
          <Path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
        </>
      );
    case "right":
      return <Path d="m9 18 6-6-6-6" />;
    case "lock":
      return (
        <>
          <Rect x={3} y={11} width={18} height={11} rx={2} />
          <Path d="M7 11V7a5 5 0 0 1 10 0v4" />
        </>
      );
    case "share":
      return <Path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8M16 6l-4-4-4 4M12 2v13" />;
    case "chat":
      return <Path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />;
    case "shield":
      return <Path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1zM9 12l2 2 4-4" />;
    case "list":
      return <Path d="m3 17 2 2 4-4M3 7l2 2 4-4M13 6h8M13 12h8M13 18h8" />;
    case "send":
      return <Path d="M14.54 21.69a.5.5 0 0 0 .94-.03l6.5-19a.5.5 0 0 0-.64-.64l-19 6.5a.5.5 0 0 0-.03.93l7.93 3.18a2 2 0 0 1 1.11 1.11zM21.85 2.15 10.91 13.09" />;
    case "check":
      return <Path d="M20 6 9 17l-5-5" />;
    case "close":
      return <Path d="M18 6 6 18M6 6l12 12" />;
    case "plus":
      return <Path d="M5 12h14M12 5v14" />;
    case "trash":
      return <Path d="M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />;
    case "left":
      return <Path d="m15 18-6-6 6-6" />;
    case "up":
      return <Path d="m18 15-6-6-6 6" />;
    case "down":
      return <Path d="m6 9 6 6 6-6" />;
    case "clip":
      return (
        <>
          <Rect x={8} y={2} width={8} height={4} rx={1} />
          <Path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2" />
        </>
      );
    case "image":
      return (
        <>
          <Rect x={3} y={3} width={18} height={18} rx={2} />
          <Circle cx={9} cy={9} r={2} />
          <Path d="m21 15-3.1-3.1a2 2 0 0 0-2.8 0L6 21" />
        </>
      );
    case "music":
      return (
        <>
          <Path d="M9 18V5l12-2v13" />
          <Circle cx={6} cy={18} r={3} />
          <Circle cx={18} cy={16} r={3} />
        </>
      );
    case "volume":
      return <Path d="M11 4.7a.7.7 0 0 0-1.2-.5L6.4 7.6A1.4 1.4 0 0 1 5.4 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.4a1.4 1.4 0 0 1 1 .4l3.4 3.4a.7.7 0 0 0 1.2-.5zM16 9a5 5 0 0 1 0 6M19.4 18.4a9 9 0 0 0 0-12.8" />;
    case "sun":
      return (
        <>
          <Circle cx={12} cy={12} r={4} />
          <Path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41" />
        </>
      );
    case "timer":
      return (
        <>
          <Path d="M10 2h4M12 14l3-3" />
          <Circle cx={12} cy={14} r={8} />
        </>
      );
    case "folder":
      return <Path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />;
    case "zap":
      return <Path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z" />;
    case "play":
      return <Path d="M6 3l14 9-14 9V3z" />;
    case "pause":
      return (
        <>
          <Rect x={6} y={4} width={4} height={16} rx={1} />
          <Rect x={14} y={4} width={4} height={16} rx={1} />
        </>
      );
    case "prev":
      return <Path d="M19 20 9 12l10-8v16zM5 19V5" />;
    case "next":
      return <Path d="m5 4 10 8-10 8V4zM19 5v14" />;
    case "minus":
      return <Path d="M5 12h14" />;
    case "cloud":
      return <Path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" />;
    case "box":
      return <Path d="M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16ZM3.3 7l8.7 5 8.7-5M12 22V12" />;
    case "search":
      return (
        <>
          <Circle cx={11} cy={11} r={8} />
          <Path d="m21 21-4.3-4.3" />
        </>
      );
    case "monitor":
      return (
        <>
          <Rect x={2} y={3} width={20} height={14} rx={2} />
          <Path d="M8 21h8M12 17v4" />
        </>
      );
    case "stop":
      return (
        <>
          <Path d="M7.9 2h8.2L22 7.9v8.2L16.1 22H7.9L2 16.1V7.9Z" />
          <Rect x={9} y={9} width={6} height={6} rx={0.5} />
        </>
      );
    case "refresh":
      return <Path d="M21 12a9 9 0 1 1-2.64-6.36L21 8M21 3v5h-5" />;
    case "file":
      return <Path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M9 13h6M9 17h4" />;
    case "edit":
      return <Path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" />;
    case "term":
      return (
        <>
          <Rect x={3} y={4} width={18} height={16} rx={2} />
          <Path d="m7 9 3 3-3 3M13 15h4" />
        </>
      );
    case "mic":
      return (
        <>
          <Rect x={9} y={3} width={6} height={11} rx={3} />
          <Path d="M5 11a7 7 0 0 0 14 0M12 18v3" />
        </>
      );
    case "globe":
      return (
        <>
          <Circle cx={12} cy={12} r={9} />
          <Path d="M3 12h18M12 3a13 13 0 0 1 0 18M12 3a13 13 0 0 0 0 18" />
        </>
      );
    case "bell":
      return <Path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9M10.3 21a1.94 1.94 0 0 0 3.4 0" />;
    case "bellOff":
      return <Path d="M8.7 3A6 6 0 0 1 18 8a21.3 21.3 0 0 0 .6 5M17 17H3s3-2 3-9a4.67 4.67 0 0 1 .3-1.7M10.3 21a1.94 1.94 0 0 0 3.4 0M2 2l20 20" />;
    case "info":
      return (
        <>
          <Circle cx={12} cy={12} r={9} />
          <Path d="M12 16v-4M12 8h.01" />
        </>
      );
    case "star":
      return <Path d="m12 2 3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" />;
    case "starFilled":
      return <Path d="m12 2 3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" />;
    case "diff":
      return <Path d="M12 3v14M5 10h14M5 21h14" />;
    case "branch":
      return (
        <>
          <Circle cx={6} cy={6} r={2.5} />
          <Circle cx={6} cy={18} r={2.5} />
          <Circle cx={18} cy={8} r={2.5} />
          <Path d="M6 8.5v7M18 10.5c0 4-3 5.5-12 5.5" />
        </>
      );
  }
}

export function Icon({ name, size = 20, color }: { name: IconName; size?: number; color: string }) {
  return (
    <Svg width={size} height={size} viewBox="0 0 24 24" fill={name === "starFilled" ? color : "none"} stroke={color} strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round">
      <Shape name={name} />
    </Svg>
  );
}
