import { Platform, StyleSheet, Text } from "react-native";
import { useTheme } from "../../theme/useTheme.ts";
import type { DiffLine } from "./diffView.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

export function DiffLines({ lines, limit }: { lines: DiffLine[]; limit?: number }) {
  const palette = useTheme();
  const shown = limit ? lines.slice(0, limit) : lines;
  const color = (sign: DiffLine["sign"]) => (sign === "-" ? palette.danger : sign === "+" ? palette.success : palette.textMuted);
  return (
    <Text selectable style={[styles.mono, { color: palette.text }]}>
      {shown.map((item, index) => (
        <Text key={index} style={{ color: color(item.sign) }}>
          {`${index ? "\n" : ""}${item.sign} ${item.line}`}
        </Text>
      ))}
      {limit && lines.length > limit ? `\n… +${lines.length - limit}` : ""}
    </Text>
  );
}

const styles = StyleSheet.create({
  mono: { fontFamily: MONO, fontSize: 12, lineHeight: 17 },
});
