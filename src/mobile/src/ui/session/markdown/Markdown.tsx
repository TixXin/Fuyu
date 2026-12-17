import { memo, useMemo } from "react";
import { StyleSheet, Text, View } from "react-native";
import { useTheme } from "../../../theme/useTheme.ts";
import { CodeBlock } from "./CodeBlock.tsx";
import { InlineText } from "./InlineText.tsx";
import { hasWideBlock } from "./layout.ts";
import { parseMarkdown, type MdBlock } from "./parse.ts";
import { TableBlock } from "./TableBlock.tsx";
import { usePacedText } from "./usePacedText.ts";

const HEADING_SIZE = [0, 19, 17.5, 16, 15, 15, 15];

function Block({ block }: { block: MdBlock }) {
  const palette = useTheme();
  switch (block.kind) {
    case "heading":
      return <InlineText inline={block.inline} style={[styles.heading, { color: palette.text, fontSize: HEADING_SIZE[block.level] }]} />;
    case "paragraph":
      return <InlineText inline={block.inline} style={[styles.text, { color: palette.text }]} />;
    case "list":
      return (
        <View style={styles.list}>
          {block.items.map((item, index) => (
            <View key={index} style={[styles.item, { paddingLeft: item.depth * 16 }]}>
              <Text style={[styles.marker, { color: item.task === undefined ? palette.textMuted : item.task ? palette.success : palette.subtle }]}>
                {item.task === undefined ? item.marker : item.task ? "☑" : "☐"}
              </Text>
              <InlineText inline={item.inline} style={[styles.text, styles.itemText, { color: palette.text }]} />
            </View>
          ))}
        </View>
      );
    case "code":
      return <CodeBlock lang={block.lang} file={block.file} text={block.text} />;
    case "table":
      return <TableBlock head={block.head} rows={block.rows} align={block.align} />;
    case "quote":
      return (
        <View style={[styles.quote, { borderLeftColor: palette.border }]}>
          {block.blocks.map((inner, index) => (
            <Block key={index} block={inner} />
          ))}
        </View>
      );
    case "rule":
      return <View style={[styles.rule, { backgroundColor: palette.border }]} />;
  }
}

export const Markdown = memo(function Markdown({ text, paced = false }: { text: string; paced?: boolean }) {
  const shown = usePacedText(text, paced);
  const blocks = useMemo(() => parseMarkdown(shown), [shown]);
  const wide = useMemo(() => hasWideBlock(blocks), [blocks]);
  return (
    <View style={[styles.wrap, wide ? styles.wrapWide : null]}>
      {blocks.map((block, index) => (
        <Block key={index} block={block} />
      ))}
    </View>
  );
});

const styles = StyleSheet.create({
  wrap: { gap: 8, maxWidth: "100%" },
  wrapWide: { width: "100%" },
  heading: { fontWeight: "800", lineHeight: 24, marginTop: 2 },
  text: { fontSize: 15, lineHeight: 22 },
  list: { gap: 3 },
  item: { flexDirection: "row", gap: 7 },
  marker: { fontSize: 15, lineHeight: 22, minWidth: 12, textAlign: "right" },
  itemText: { flexShrink: 1, minWidth: 0 },
  quote: { borderLeftWidth: 3, paddingLeft: 10, gap: 6 },
  rule: { height: StyleSheet.hairlineWidth, marginVertical: 4 },
});
