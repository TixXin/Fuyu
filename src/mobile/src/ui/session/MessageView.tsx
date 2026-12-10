import { Platform, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";

export type Block =
  | { kind: "text"; text: string }
  | { kind: "thinking"; summary: string }
  | { kind: "toolUse"; callId?: string; name: string; input?: string }
  | { kind: "toolResult"; callId?: string; name?: string; output: string; isError: boolean; truncated: boolean }
  | { kind: "approval"; text: string }
  | { kind: "error"; message: string };

export type Message = { id: string; seq: number; role: string; blocks: Block[]; model?: string; timestamp?: number };

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

function clip(text: string, max: number): string {
  const flat = text.trim();
  return flat.length > max ? `${flat.slice(0, max)}…` : flat;
}

function BlockView({ block, mine }: { block: Block; mine: boolean }) {
  const palette = useTheme();
  const t = useText();
  const ink = mine ? palette.onInk : palette.text;
  switch (block.kind) {
    case "text":
      return (
        <Text selectable style={[styles.text, { color: ink }]}>
          {block.text.trim()}
        </Text>
      );
    case "thinking":
      return block.summary.trim() ? (
        <Text numberOfLines={3} style={[styles.thinking, { color: palette.textMuted }]}>
          {t("sessionThinking")} {block.summary.trim()}
        </Text>
      ) : null;
    case "toolUse":
      return (
        <View style={[styles.tool, { backgroundColor: palette.group }]}>
          <Text numberOfLines={2} style={[styles.mono, { color: palette.text }]}>
            <Text style={styles.toolName}>{block.name}</Text>
            {block.input ? `  ${clip(block.input, 160)}` : ""}
          </Text>
        </View>
      );
    case "toolResult":
      return (
        <View style={[styles.tool, { backgroundColor: palette.group }]}>
          <Text numberOfLines={4} style={[styles.mono, { color: block.isError ? palette.danger : palette.textMuted }]}>
            {clip(block.output, 400) || t("sessionNoOutput")}
          </Text>
        </View>
      );
    case "approval":
      return <Text style={[styles.note, { color: palette.wait }]}>{block.text}</Text>;
    case "error":
      return <Text style={[styles.note, { color: palette.danger }]}>{block.message}</Text>;
  }
}

export function MessageView({ message }: { message: Message }) {
  const palette = useTheme();
  const mine = message.role === "user";
  const blocks = message.blocks.filter((block) => block.kind !== "toolResult" || mine || block.output.trim() || block.isError);
  if (!blocks.length) return null;
  const onlyTools = blocks.every((block) => block.kind === "toolUse" || block.kind === "toolResult");
  return (
    <View style={[styles.row, mine ? styles.right : styles.left]}>
      <View style={[styles.bubble, onlyTools ? styles.bare : null, mine ? { backgroundColor: palette.ink } : onlyTools ? null : { backgroundColor: palette.surface, borderColor: palette.border, borderWidth: StyleSheet.hairlineWidth }]}>
        {blocks.map((block, index) => (
          <BlockView key={index} block={block} mine={mine} />
        ))}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { paddingHorizontal: 14, paddingVertical: 4, flexDirection: "row" },
  left: { justifyContent: "flex-start" },
  right: { justifyContent: "flex-end" },
  bubble: { maxWidth: "88%", borderRadius: 20, paddingHorizontal: 14, paddingVertical: 10, gap: 8 },
  bare: { paddingHorizontal: 0, paddingVertical: 0, maxWidth: "100%" },
  text: { fontSize: 15, lineHeight: 22 },
  thinking: { fontSize: 13, lineHeight: 18, fontStyle: "italic" },
  tool: { borderRadius: 12, paddingHorizontal: 10, paddingVertical: 7 },
  mono: { fontFamily: MONO, fontSize: 12, lineHeight: 17 },
  toolName: { fontWeight: "700" },
  note: { fontSize: 13, lineHeight: 18, fontWeight: "600" },
});
