import { useMemo } from "react";
import { ScrollView, StyleSheet, View } from "react-native";
import { useTheme } from "../../../theme/useTheme.ts";
import { InlineText } from "./InlineText.tsx";
import { columnWidths } from "./layout.ts";
import { plainText, type Inline } from "./parse.ts";

type Props = { head: Inline[][]; rows: Inline[][][]; align: ("left" | "center" | "right")[] };

const CELL_MIN = 64;
const CELL_MAX = 240;
const FONT = 13.5;
const PAD = 22;

export function TableBlock({ head, rows, align }: Props) {
  const palette = useTheme();
  const widths = useMemo(() => columnWidths(head.map((title, column) => [plainText(title), ...rows.map((row) => plainText(row[column] ?? []))]), FONT, CELL_MIN, CELL_MAX, PAD), [head, rows]);
  const cell = (content: Inline[], column: number, strong: boolean) => (
    <View key={column} style={[styles.cell, { width: widths[column], borderColor: palette.border }]}>
      <InlineText inline={content} style={[styles.text, { color: palette.text, textAlign: align[column] ?? "left" }, strong ? styles.head : null]} />
    </View>
  );
  return (
    <ScrollView horizontal nestedScrollEnabled showsHorizontalScrollIndicator style={[styles.box, { borderColor: palette.border }]}>
      <View>
        <View style={[styles.row, { backgroundColor: palette.group }]}>{head.map((content, column) => cell(content, column, true))}</View>
        {rows.map((row, index) => (
          <View key={index} style={styles.row}>
            {row.map((content, column) => cell(content, column, false))}
          </View>
        ))}
      </View>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  box: { borderRadius: 10, borderWidth: StyleSheet.hairlineWidth, flexGrow: 0 },
  row: { flexDirection: "row" },
  cell: { paddingHorizontal: 10, paddingVertical: 7, borderRightWidth: StyleSheet.hairlineWidth, borderBottomWidth: StyleSheet.hairlineWidth },
  text: { fontSize: FONT, lineHeight: 19 },
  head: { fontWeight: "700" },
});
