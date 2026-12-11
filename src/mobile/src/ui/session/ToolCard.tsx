import { useMemo, useState, type ReactNode } from "react";
import { Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import type { ToolBlock } from "./MessageView.tsx";
import { editDiff, prettyInput, toolLabel, type EditDiff } from "./toolLabel.ts";
import { diffCounts } from "./toolStats.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const OUTPUT_LIMIT = 3000;
const DIFF_LIMIT = 80;

function StatusMark({ block, palette }: { block: ToolBlock; palette: Palette }) {
  if (!block.result) return <View style={[styles.dot, { backgroundColor: palette.run }]} />;
  return block.result.isError ? <Icon name="close" size={14} color={palette.danger} /> : <Icon name="check" size={14} color={palette.subtle} />;
}

function DiffLines({ diff, palette }: { diff: EditDiff; palette: Palette }) {
  const lines = [...diff.removed.map((line) => ({ sign: "-", line })), ...diff.added.map((line) => ({ sign: "+", line }))];
  const shown = lines.slice(0, DIFF_LIMIT);
  return (
    <Text selectable style={[styles.mono, { color: palette.text }]}>
      {shown.map((item, index) => (
        <Text key={index} style={{ color: item.sign === "-" ? palette.danger : palette.success }}>
          {`${index ? "\n" : ""}${item.sign} ${item.line}`}
        </Text>
      ))}
      {lines.length > DIFF_LIMIT ? `\n… +${lines.length - DIFF_LIMIT}` : ""}
    </Text>
  );
}

function Section({ title, children, palette }: { title: string; children: ReactNode; palette: Palette }) {
  return (
    <View style={styles.section}>
      <Text style={[styles.sectionTitle, { color: palette.textMuted }]}>{title}</Text>
      <ScrollView nestedScrollEnabled style={[styles.scroll, { backgroundColor: palette.background }]} contentContainerStyle={styles.scrollInner}>
        {children}
      </ScrollView>
    </View>
  );
}

export function ToolCard({ block }: { block: ToolBlock }) {
  const palette = useTheme();
  const t = useText();
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState(false);
  const label = useMemo(() => toolLabel(block.name, block.input), [block.name, block.input]);
  const diff = useMemo(() => (label.verb === "toolEdited" || label.verb === "toolWrote" ? editDiff(block.input) : null), [label.verb, block.input]);
  const counts = diffCounts(block.result, diff);
  const output = block.result?.output ?? "";
  const shown = all ? output : output.slice(0, OUTPUT_LIMIT);
  const title = label.verb ? t(label.verb) : label.name || t("sessionOutput");
  const failed = block.result?.isError === true;
  return (
    <View style={[styles.card, { backgroundColor: palette.group, borderColor: failed ? palette.danger : "transparent" }]}>
      <Pressable accessibilityRole="button" accessibilityState={{ expanded: open }} onPress={() => setOpen(!open)} style={styles.head}>
        <StatusMark block={block} palette={palette} />
        <Text numberOfLines={1} style={[styles.headText, { color: palette.text }]}>
          <Text style={styles.verb}>{title}</Text>
          {label.target ? <Text style={[styles.target, { color: palette.textMuted }]}>{`  ${label.target}`}</Text> : null}
        </Text>
        {counts ? (
          <Text style={styles.counts}>
            <Text style={{ color: palette.success }}>{`+${counts.added}`}</Text>
            <Text style={{ color: palette.danger }}>{` −${counts.removed}`}</Text>
          </Text>
        ) : null}
        <Icon name={open ? "down" : "right"} size={14} color={palette.subtle} />
      </Pressable>
      {open ? (
        <View style={styles.body}>
          {diff ? (
            <Section title={t("sessionInput")} palette={palette}>
              <DiffLines diff={diff} palette={palette} />
            </Section>
          ) : block.input ? (
            <Section title={t("sessionInput")} palette={palette}>
              <Text selectable style={[styles.mono, { color: palette.text }]}>
                {prettyInput(block.input)}
              </Text>
            </Section>
          ) : null}
          {block.result ? (
            <Section title={t("sessionOutput")} palette={palette}>
              <Text selectable style={[styles.mono, { color: failed ? palette.danger : palette.text }]}>
                {shown.trim() || t("sessionNoOutput")}
              </Text>
            </Section>
          ) : null}
          {output.length > OUTPUT_LIMIT && !all ? (
            <Pressable accessibilityRole="button" hitSlop={8} onPress={() => setAll(true)}>
              <Text style={[styles.link, { color: palette.textMuted }]}>{t("sessionShowAll", { count: output.length })}</Text>
            </Pressable>
          ) : null}
          {block.result?.truncated ? <Text style={[styles.note, { color: palette.subtle }]}>{t("sessionOutputCut")}</Text> : null}
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: 12, borderWidth: StyleSheet.hairlineWidth },
  head: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 10, minHeight: 36 },
  dot: { width: 7, height: 7, borderRadius: 4, marginHorizontal: 3.5 },
  headText: { flex: 1, minWidth: 0, fontSize: 13 },
  verb: { fontWeight: "700" },
  target: { fontFamily: MONO, fontSize: 12 },
  counts: { fontFamily: MONO, fontSize: 11.5, fontWeight: "700" },
  body: { paddingHorizontal: 10, paddingBottom: 10, gap: 8 },
  section: { gap: 4 },
  sectionTitle: { fontSize: 11.5, fontWeight: "700" },
  scroll: { maxHeight: 240, borderRadius: 8 },
  scrollInner: { padding: 8 },
  mono: { fontFamily: MONO, fontSize: 12, lineHeight: 17 },
  link: { fontSize: 12.5, fontWeight: "700" },
  note: { fontSize: 12 },
});
