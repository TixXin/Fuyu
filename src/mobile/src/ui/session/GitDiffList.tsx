import { ActivityIndicator, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { diffLinePrefix, type GitDiffLine } from "../../core/sessionGit.ts";
import { useText } from "../../i18n/useText.ts";
import { radius } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

type Props = {
  lines: readonly GitDiffLine[];
  totalLines: number;
  hasMore: boolean;
  loadingMore: boolean;
  truncated?: boolean;
  onLoadMore: () => void;
};

function lineNumLabel(n: number | undefined): string {
  return typeof n === "number" ? String(n) : "";
}

export function GitDiffList({ lines, totalLines, hasMore, loadingMore, truncated, onLoadMore }: Props) {
  const palette = useTheme();
  const t = useText();

  const rowBg = (kind: GitDiffLine["kind"]) => {
    if (kind === "add") return palette.successSoft;
    if (kind === "del") return palette.dangerSoft;
    if (kind === "hunk" || kind === "meta") return palette.group;
    return palette.surface;
  };

  const borderTone = (kind: GitDiffLine["kind"]) => {
    if (kind === "add") return palette.success;
    if (kind === "del") return palette.danger;
    if (kind === "hunk") return palette.run;
    return "transparent";
  };

  const prefixTone = (kind: GitDiffLine["kind"]) => {
    if (kind === "add") return palette.success;
    if (kind === "del") return palette.danger;
    return palette.subtle;
  };

  return (
    <View style={styles.wrap}>
      <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.hint, { color: palette.textMuted }]}>
        {t("changesDiffHorizontalHint")}
      </Text>
      <View style={[styles.frame, { borderColor: palette.border, backgroundColor: palette.surface }]}>
        <ScrollView horizontal showsHorizontalScrollIndicator nestedScrollEnabled contentContainerStyle={styles.hContent}>
          <View style={styles.rows}>
            {lines.map((line, index) => {
              const isHunk = line.kind === "hunk" || line.kind === "meta";
              const prefix = diffLinePrefix(line.kind);
              return (
                <View
                  key={index}
                  style={[
                    styles.row,
                    { backgroundColor: rowBg(line.kind), borderLeftColor: borderTone(line.kind) },
                  ]}
                >
                  {isHunk ? (
                    <Text selectable style={[styles.hunkText, { color: line.kind === "hunk" ? palette.run : palette.textMuted }]}>
                      {line.text}
                    </Text>
                  ) : (
                    <>
                      <Text style={[styles.lineNum, { color: palette.subtle }]}>{lineNumLabel(line.oldLine)}</Text>
                      <Text style={[styles.lineNum, { color: palette.subtle }]}>{lineNumLabel(line.newLine)}</Text>
                      <Text style={[styles.sign, { color: prefixTone(line.kind) }]}>{prefix}</Text>
                      <Text selectable style={[styles.code, { color: palette.text }]}>
                        {line.text || " "}
                      </Text>
                    </>
                  )}
                </View>
              );
            })}
          </View>
        </ScrollView>
      </View>
      {truncated ? (
        <View style={[styles.notice, { backgroundColor: palette.group, borderColor: palette.border }]}>
          <Text style={[styles.noticeText, { color: palette.textMuted }]}>{t("changesDiffTruncatedNote")}</Text>
        </View>
      ) : null}
      {hasMore ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={loadingMore ? t("changesDiffLoadingMore") : t("changesDiffLoadMore", { shown: lines.length, total: totalLines })}
          accessibilityState={{ disabled: loadingMore, busy: loadingMore }}
          disabled={loadingMore}
          onPress={() => {
            hapticTap();
            onLoadMore();
          }}
          style={({ pressed }) => [
            styles.moreBtn,
            { backgroundColor: palette.fill, borderColor: palette.border },
            pressed && styles.pressed,
          ]}
        >
          {loadingMore ? (
            <ActivityIndicator size="small" color={palette.text} />
          ) : (
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.moreText, { color: palette.text }]}>
              {t("changesDiffLoadMore", { shown: lines.length, total: totalLines })}
            </Text>
          )}
        </Pressable>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { gap: 10 },
  hint: { fontSize: 12, paddingHorizontal: 4 },
  frame: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  hContent: { flexGrow: 1 },
  rows: { minWidth: "100%" },
  row: {
    flexDirection: "row",
    alignItems: "flex-start",
    borderLeftWidth: 3,
    paddingVertical: 2,
    paddingRight: 14,
  },
  hunkText: {
    fontFamily: MONO,
    fontSize: 11.5,
    lineHeight: 18,
    paddingHorizontal: 10,
    paddingVertical: 3,
    fontWeight: "600",
  },
  lineNum: {
    width: 34,
    textAlign: "right",
    fontFamily: MONO,
    fontSize: 11,
    lineHeight: 18,
    paddingRight: 6,
    fontVariant: ["tabular-nums"],
  },
  sign: {
    width: 16,
    textAlign: "center",
    fontFamily: MONO,
    fontSize: 12.5,
    lineHeight: 18,
    fontWeight: "800",
  },
  code: {
    fontFamily: MONO,
    fontSize: 12.5,
    lineHeight: 18,
    paddingLeft: 2,
  },
  notice: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: 12 },
  noticeText: { fontSize: 12.5, lineHeight: 18 },
  moreBtn: {
    minHeight: 44,
    borderRadius: radius.pill,
    borderWidth: StyleSheet.hairlineWidth,
    paddingHorizontal: 16,
    paddingVertical: 10,
    alignItems: "center",
    justifyContent: "center",
  },
  moreText: { fontSize: 14, fontWeight: "600", textAlign: "center" },
  pressed: { opacity: 0.7 },
});
