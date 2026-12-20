import * as Clipboard from "expo-clipboard";
import { memo, useEffect, useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { messageAccess } from "./messageAccess.ts";
import { useScreenReader } from "./useScreenReader.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { hapticSuccess } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { ErrorBlockView } from "./ErrorBlockView.tsx";
import { FoldText } from "./FoldText.tsx";
import { hasWideMarkdown } from "./markdown/layout.ts";
import { Markdown } from "./markdown/Markdown.tsx";
import { parseUserMessageAttachments, sentAttachments, type SentAttachmentRecord } from "./sentAttachments.ts";
import { SentAttachmentList } from "./SentAttachmentList.tsx";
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

function formatClock(timestamp: number | undefined): string | null {
  if (typeof timestamp !== "number" || !Number.isFinite(timestamp) || timestamp <= 0) return null;
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return null;
  const h = String(date.getHours()).padStart(2, "0");
  const m = String(date.getMinutes()).padStart(2, "0");
  return `${h}:${m}`;
}

function copyableText(blocks: Block[], mine: boolean, records: readonly SentAttachmentRecord[]): string {
  return blocks
    .filter((block): block is Extract<Block, { kind: "text" }> => block.kind === "text")
    .map((block) => {
      if (!mine) return block.text.trim();
      const parsed = parseUserMessageAttachments(block.text.trim(), records);
      if (parsed.text) return parsed.text;
      return parsed.attachments.map((item) => item.name).join(" ");
    })
    .filter(Boolean)
    .join("\n\n");
}

function BlockView({ block, mine, fresh, records, failureReason }: { block: Block; mine: boolean; fresh: boolean; records: readonly SentAttachmentRecord[]; failureReason?: string | null }) {
  const palette = useTheme();
  const ink = mine ? palette.onInk : palette.text;
  switch (block.kind) {
    case "text": {
      if (!mine) return <Markdown text={block.text.trim()} paced={fresh} />;
      const parsed = parseUserMessageAttachments(block.text.trim(), records);
      if (!parsed.attachments.length) {
        return <FoldText text={parsed.text} lines={10} style={[styles.text, { color: ink }]} linkColor={palette.onInk} />;
      }
      return (
        <View style={styles.userAttachments}>
          <SentAttachmentList items={parsed.attachments} />
          {parsed.text ? <FoldText text={parsed.text} lines={10} style={[styles.text, { color: ink }]} linkColor={palette.onInk} /> : null}
        </View>
      );
    }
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
      return <ErrorBlockView message={block.message} failureReason={failureReason} />;
  }
}

function isTool(block: Block): boolean {
  return block.kind === "tool" || block.kind === "toolUse" || block.kind === "toolResult" || block.kind === "thinking";
}

export const MessageView = memo(function MessageView({
  message,
  fresh = false,
  sessionKey,
  failureReason,
  onCopied,
}: {
  message: Message;
  fresh?: boolean;
  sessionKey?: string;
  failureReason?: string | null;
  onCopied?: () => void;
}) {
  const palette = useTheme();
  const t = useText();
  const [copied, setCopied] = useState(false);
  const screenReader = useScreenReader();

  useEffect(() => {
    if (!copied) return undefined;
    const timer = setTimeout(() => setCopied(false), 1600);
    return () => clearTimeout(timer);
  }, [copied]);

  const mine = message.role === "user";
  const blocks = message.blocks;
  if (!blocks.length) return null;
  const bare = blocks.every(isTool);
  const wide = !mine && !bare && blocks.some((block) => block.kind === "text" && hasWideMarkdown(block.text));
  const records = mine && !bare ? sentAttachments.list(sessionKey) : [];
  const plain = bare ? "" : copyableText(blocks, mine && !bare, records);
  const metaParts = !mine && !bare ? [message.model, formatClock(message.timestamp)].filter(Boolean) : [];

  const access = messageAccess({ plain, mine: mine && !bare, bare, hasMeta: metaParts.length > 0, screenReader });

  const copy = () => {
    if (!plain) return;
    void Clipboard.setStringAsync(plain).then(() => {
      hapticSuccess();
      setCopied(true);
      onCopied?.();
    });
  };

  const bubbleContent = (
    <View
      style={[
        styles.bubble,
        wide ? styles.bubbleWide : null,
        bare ? styles.bare : null,
        bare
          ? null
          : mine
            ? { backgroundColor: palette.ink }
            : { backgroundColor: palette.surface, borderColor: palette.border, borderWidth: StyleSheet.hairlineWidth },
      ]}
    >
      {blocks.map((block, index) => (
        <BlockView key={index} block={block} mine={mine && !bare} fresh={fresh} records={records} failureReason={failureReason} />
      ))}
    </View>
  );

  return (
    <View style={[styles.row, mine && !bare ? styles.right : styles.left]}>
      <View style={[styles.stack, wide ? styles.stackWide : null, mine && !bare ? styles.stackRight : styles.stackLeft, bare ? styles.stackBare : null]}>
        {plain && !wide ? (
          <Pressable
            accessible={access.bubbleFocusable}
            delayLongPress={320}
            onLongPress={copy}
            style={styles.bubbleWrap}
          >
            {bubbleContent}
          </Pressable>
        ) : (
          bubbleContent
        )}
        {access.foot ? (
          <View style={styles.foot}>
            {metaParts.length > 0 ? (
              <Text numberOfLines={1} style={[styles.meta, { color: palette.subtle }]}>
                {metaParts.join(" · ")}
              </Text>
            ) : null}
            {access.copyButton ? (
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={copied ? t("sessionCopiedMessage") : t("sessionCopyMessage")}
                onPress={copy}
                style={({ pressed }) => [styles.copyBtn, pressed ? styles.pressed : null]}
              >
                <Icon name={copied ? "check" : "copy"} size={14} color={copied ? palette.success : palette.subtle} />
              </Pressable>
            ) : null}
          </View>
        ) : null}
      </View>
    </View>
  );
});

const styles = StyleSheet.create({
  row: { paddingHorizontal: 14, paddingVertical: 4, flexDirection: "row" },
  left: { justifyContent: "flex-start" },
  right: { justifyContent: "flex-end" },
  stack: { maxWidth: "88%" },
  stackWide: { width: "88%" },
  stackLeft: { alignItems: "flex-start" },
  stackRight: { alignItems: "flex-end" },
  stackBare: { maxWidth: "100%", width: "100%" },
  bubbleWrap: { maxWidth: "100%" },
  bubble: { maxWidth: "100%", borderRadius: 20, paddingHorizontal: 14, paddingVertical: 10, gap: 8 },
  bubbleWide: { width: "100%" },
  bare: { paddingHorizontal: 0, paddingVertical: 0, maxWidth: "100%", width: "100%", gap: 6 },
  userAttachments: { gap: 8 },
  text: { fontSize: 15, lineHeight: 22 },
  note: { fontSize: 13, lineHeight: 18, fontWeight: "600" },
  foot: { flexDirection: "row", alignItems: "center", gap: 4, paddingLeft: 6, marginTop: -4 },
  meta: { fontSize: 11.5, fontVariant: ["tabular-nums"] },
  copyBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center", marginLeft: -6 },
  pressed: { opacity: 0.6 },
});
