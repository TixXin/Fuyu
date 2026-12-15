import { memo } from "react";
import { StyleSheet, Text, View } from "react-native";
import { useTheme } from "../../theme/useTheme.ts";
import { FoldText } from "./FoldText.tsx";
import { Markdown } from "./markdown/Markdown.tsx";
import { ThinkingRow } from "./ThinkingRow.tsx";
import { ToolCard } from "./ToolCard.tsx";

export type ToolResultBlock = { kind: "toolResult"; callId?: string; name?: string; output: string; isError: boolean; truncated: boolean; exitCode?: number; durationMs?: number; added?: number; removed?: number };
export type ToolEdit = { path: string; oldText?: string; newText?: string; patch?: string };
export type ToolBlock = { kind: "tool"; name: string; input?: string; edit?: ToolEdit; result?: ToolResultBlock };

export type Block =
  | { kind: "text"; text: string }
  | { kind: "thinking"; summary: string }
  | { kind: "toolUse"; callId?: string; name: string; input?: string; edit?: ToolEdit }
  | ToolResultBlock
  | ToolBlock
  | { kind: "approval"; text: string }
  | { kind: "error"; message: string };

export type Message = { id: string; seq: number; role: string; blocks: Block[]; model?: string; timestamp?: number };

function BlockView({ block, mine, fresh }: { block: Block; mine: boolean; fresh: boolean }) {
  const palette = useTheme();
  const ink = mine ? palette.onInk : palette.text;
  switch (block.kind) {
    case "text":
      return mine ? (
        <FoldText text={block.text.trim()} lines={10} style={[styles.text, { color: ink }]} linkColor={palette.onInk} />
      ) : (
        <Markdown text={block.text.trim()} paced={fresh} />
      );
    case "thinking":
      return block.summary.trim() ? <ThinkingRow summary={block.summary.trim()} /> : null;
    case "tool":
      return <ToolCard block={block} />;
    case "toolUse":
      return <ToolCard block={{ kind: "tool", name: block.name, input: block.input }} />;
    case "toolResult":
      return <ToolCard block={{ kind: "tool", name: block.name ?? "", result: block }} />;
    case "approval":
      return <Text style={[styles.note, { color: palette.wait }]}>{block.text}</Text>;
    case "error":
      return <Text style={[styles.note, { color: palette.danger }]}>{block.message}</Text>;
  }
}

function isTool(block: Block): boolean {
  return block.kind === "tool" || block.kind === "toolUse" || block.kind === "toolResult" || block.kind === "thinking";
}

export const MessageView = memo(function MessageView({ message, fresh = false }: { message: Message; fresh?: boolean }) {
  const palette = useTheme();
  const mine = message.role === "user";
  const blocks = message.blocks;
  if (!blocks.length) return null;
  const bare = blocks.every(isTool);
  return (
    <View style={[styles.row, mine && !bare ? styles.right : styles.left]}>
      <View
        style={[
          styles.bubble,
          bare ? styles.bare : null,
          bare ? null : mine ? { backgroundColor: palette.ink } : { backgroundColor: palette.surface, borderColor: palette.border, borderWidth: StyleSheet.hairlineWidth },
        ]}
      >
        {blocks.map((block, index) => (
          <BlockView key={index} block={block} mine={mine && !bare} fresh={fresh} />
        ))}
      </View>
    </View>
  );
});

const styles = StyleSheet.create({
  row: { paddingHorizontal: 14, paddingVertical: 4, flexDirection: "row" },
  left: { justifyContent: "flex-start" },
  right: { justifyContent: "flex-end" },
  bubble: { maxWidth: "88%", borderRadius: 20, paddingHorizontal: 14, paddingVertical: 10, gap: 8, overflow: "hidden" },
  bare: { paddingHorizontal: 0, paddingVertical: 0, maxWidth: "100%", width: "100%", gap: 6 },
  text: { fontSize: 15, lineHeight: 22 },
  note: { fontSize: 13, lineHeight: 18, fontWeight: "600" },
});
