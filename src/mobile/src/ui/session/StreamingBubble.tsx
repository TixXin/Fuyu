import { useEffect, useState } from "react";
import { ActivityIndicator, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { AnnounceOnChange } from "./AnnounceOnChange.tsx";
import { cleanAssistantMessageText } from "./messageClean.ts";
import { hasWideMarkdown } from "./markdown/layout.ts";
import { Markdown } from "./markdown/Markdown.tsx";
import { ThinkingRow } from "./ThinkingRow.tsx";
import { nextStreamShown, STREAM_PACE_MS, type StreamDraft } from "./transcriptStream.ts";

export function StreamingBubble({ draft, paused = false }: { draft: StreamDraft; paused?: boolean }) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const targetText = draft.text;
  const [shownLen, setShownLen] = useState(() => (reduced ? targetText.length : 0));
  const catchingUp = !reduced && !paused && shownLen < targetText.length;

  useEffect(() => {
    if (paused) return undefined;
    if (reduced) {
      setShownLen(targetText.length);
      return undefined;
    }
    if (!catchingUp) {
      setShownLen((current) => (current > targetText.length ? targetText.length : current));
      return undefined;
    }
    const timer = setInterval(() => {
      setShownLen((current) => {
        const next = nextStreamShown(targetText, current, false);
        if (next >= targetText.length) clearInterval(timer);
        return next;
      });
    }, STREAM_PACE_MS);
    return () => clearInterval(timer);
  }, [targetText, reduced, paused, catchingUp]);

  const shownText = cleanAssistantMessageText(reduced ? targetText : targetText.slice(0, shownLen));
  const thinking = draft.thinking.trim();
  if (!shownText && !thinking) return null;
  const wide = shownText ? hasWideMarkdown(shownText) : false;

  return (
    <View style={styles.row}>
      <AnnounceOnChange text={t("streamWriting")} />
      <View style={[styles.bubble, wide ? styles.bubbleWide : null, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        {thinking ? <ThinkingRow summary={thinking} /> : null}
        {shownText ? <Markdown text={shownText} paced={false} /> : null}
        {draft.phase === "delta" ? (
          <View style={styles.foot}>
            {reduced ? (
              <View style={[styles.dot, { backgroundColor: palette.run }]} />
            ) : (
              <ActivityIndicator size="small" color={palette.run} style={styles.spinner} />
            )}
            <Text style={[styles.footText, { color: palette.textMuted }]}>{t("streamWriting")}</Text>
          </View>
        ) : null}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { paddingHorizontal: 14, paddingVertical: 4, flexDirection: "row", justifyContent: "flex-start" },
  bubble: { maxWidth: "88%", borderRadius: 20, paddingHorizontal: 14, paddingVertical: 10, gap: 8, borderWidth: StyleSheet.hairlineWidth },
  bubbleWide: { width: "88%" },
  foot: { flexDirection: "row", alignItems: "center", gap: 6 },
  spinner: { transform: [{ scale: 0.72 }] },
  dot: { width: 7, height: 7, borderRadius: 4 },
  footText: { fontSize: 12, fontWeight: "600" },
});
