import { useEffect, useMemo, useState } from "react";
import { Platform, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { PulseDot } from "../PulseDot.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";
import { AnnounceOnChange } from "./AnnounceOnChange.tsx";
import type { Message } from "./MessageView.tsx";
import { deriveWorkingActivity, workingVerbKey } from "./workingActivity.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const TICK_MS = 1000;

type Props = {
  working: boolean;
  messages: Message[] | null;
  turnStartedAt?: number;
  hasStreamDraft: boolean;
};

export function WorkingStatusRow({ working, messages, turnStartedAt, hasStreamDraft }: Props) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const active = working && !hasStreamDraft;
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    if (!active) return undefined;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), TICK_MS);
    return () => clearInterval(timer);
  }, [active]);

  const activity = useMemo(
    () => deriveWorkingActivity({ working, messages, turnStartedAt, hasStreamDraft, now }),
    [working, messages, turnStartedAt, hasStreamDraft, now],
  );

  if (!activity) return null;

  const timeText = activity.elapsed
    ? activity.elapsed.minutes > 0
      ? t("workMinSec", { m: activity.elapsed.minutes, s: String(activity.elapsed.seconds).padStart(2, "0") })
      : t("workSec", { s: activity.elapsed.seconds })
    : null;

  let title = t("workingReplying");
  let detail: string | null = null;
  if (activity.tool && activity.toolRunning) {
    const verbKey = workingVerbKey(activity.tool.verb);
    title = verbKey ? t(verbKey) : t("workingToolOther", { name: activity.tool.name || t("sessionOutput") });
    detail = activity.tool.target;
  }

  let afterTool: string | null = null;
  if (activity.tool && !activity.toolRunning) {
    const doneVerb = activity.tool.verb ? t(activity.tool.verb) : activity.tool.name;
    const summary = activity.tool.target ? `${doneVerb} ${activity.tool.target}` : doneVerb;
    if (summary) afterTool = t("workingAfterTool", { tool: summary });
  }
  const elapsedText = timeText ? t("workingElapsed", { time: timeText }) : null;

  return (
    <View style={styles.row}>
      <AnnounceOnChange text={title} />
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        {reduced ? (
          <View style={[styles.dot, { backgroundColor: palette.run }]} />
        ) : (
          <View style={styles.pulseWrap}>
            <PulseDot color={palette.run} size={8} active />
          </View>
        )}
        <View style={styles.textWrap}>
          <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
            <Text style={styles.titleMain}>{title}</Text>
            {detail ? <Text style={[styles.detail, { color: palette.textMuted }]}>{`  ${detail}`}</Text> : null}
          </Text>
          {afterTool ? (
            <Text numberOfLines={1} style={[styles.sub, { color: palette.textMuted }]}>
              {afterTool}
            </Text>
          ) : null}
          {elapsedText ? (
            <Text numberOfLines={1} style={[styles.elapsed, { color: palette.subtle }]}>
              {elapsedText}
            </Text>
          ) : null}
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { paddingHorizontal: 14, paddingVertical: 4 },
  card: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingVertical: 10, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  dot: { width: 8, height: 8, borderRadius: 4, marginHorizontal: 5 },
  pulseWrap: { width: 22, height: 22, alignItems: "center", justifyContent: "center" },
  textWrap: { flex: 1, minWidth: 0 },
  title: { fontSize: 13.5 },
  titleMain: { fontWeight: "700" },
  detail: { fontFamily: MONO, fontSize: 12 },
  sub: { fontSize: 12, marginTop: 2 },
  elapsed: { fontSize: 11.5, marginTop: 2, fontVariant: ["tabular-nums"] },
});
