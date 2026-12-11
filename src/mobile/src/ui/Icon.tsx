import Svg, { Circle, Path, Rect } from "react-native-svg";

export type IconName = "scan" | "gear" | "laptop" | "copy" | "right" | "lock" | "share" | "chat" | "shield" | "list" | "send" | "check" | "close" | "plus" | "trash" | "left" | "clip" | "image" | "search";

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
    case "search":
      return (
        <>
          <Circle cx={11} cy={11} r={8} />
          <Path d="m21 21-4.3-4.3" />
        </>
      );
  }
}

export function Icon({ name, size = 20, color }: { name: IconName; size?: number; color: string }) {
  return (
    <Svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round">
      <Shape name={name} />
    </Svg>
  );
}
