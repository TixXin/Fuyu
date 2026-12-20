import { useMemo } from "react";
import { ScrollView, StyleSheet, View } from "react-native";
import { useTheme } from "../../../theme/useTheme.ts";
import { InlineText } from "./InlineText.tsx";
import { columnWidths } from "./layout.ts";
import { plainText, type Inline } from "./parse.ts";

type Props = { head: Inline[][]; rows: Inline[][][]; align: ("left" | "center" | "right")[] };

const CELL_MIN = 72;
const CELL_MAX = 240;
const FONT = 13.5;
const PAD = 26;

export function TableBlock({ head, rows, align }: Props) {
  const palette = useTheme();
  const widths = useMemo(
    () =>
      columnWidths(
        head.map((title, column) => [plainText(title), ...rows.map((row) => plainText(row[column] ?? []))]),
        FONT * 1.05,
        CELL_MIN,
        CELL_MAX,
        PAD,
      ),
    [head, rows],
  );
  const lastColumn = head.length - 1;
  const cell = (content: Inline[], column: number, strong: boolean, isLastRow: boolean) => (
    <View
      key={column}
      style={[
        styles.cell,
        { width: widths[column], borderColor: palette.border },
        column === lastColumn ? styles.lastColumn : null,
        isLastRow ? styles.lastRow : null,
      ]}
    >
      <InlineText inline={content} style={[styles.text, { color: palette.text, textAlign: align[column] ?? "left" }, strong ? styles.head : null]} />
    </View>
  );
  return (
    <View style={[styles.frame, { borderColor: palette.border }]}>
      <ScrollView horizontal nestedScrollEnabled showsHorizontalScrollIndicator style={styles.scroll}>
        <View>
          <View style={[styles.row, { backgroundColor: palette.group }]}>{head.map((content, column) => cell(content, column, true, rows.length === 0))}</View>
          {rows.map((row, index) => (
            <View key={index} style={styles.row}>
              {row.map((content, column) => cell(content, column, false, index === rows.length - 1))}
            </View>
          ))}
        </View>
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  frame: { width: "100%", maxWidth: "100%", borderRadius: 10, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  scroll: { flexGrow: 0, flexShrink: 0, maxWidth: "100%" },
  row: { flexDirection: "row" },
  cell: { paddingHorizontal: 10, paddingVertical: 7, borderRightWidth: StyleSheet.hairlineWidth, borderBottomWidth: StyleSheet.hairlineWidth },
  lastColumn: { borderRightWidth: 0 },
  lastRow: { borderBottomWidth: 0 },
  text: { fontSize: FONT, lineHeight: 19 },
  head: { fontWeight: "700" },
});
