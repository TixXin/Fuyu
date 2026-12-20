import { useEffect, useState } from "react";
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { hapticTap } from "../haptics.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { animateLayout } from "../motion.ts";
import { PulseDot } from "../PulseDot.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";
import { Markdown } from "./markdown/Markdown.tsx";
import type { Block } from "./MessageView.tsx";
import { ThinkingRow } from "./ThinkingRow.tsx";
import { ToolCard } from "./ToolCard.tsx";
import { toolLabel } from "./toolLabel.ts";
import { durationParts, type WorkGroup } from "./turns.ts";

const VERB_ICONS: Record<string, IconName> = { toolRan: "term", toolRead: "file", toolEdited: "edit", toolWrote: "edit", toolSearched: "search", toolWebSearched: "search", toolListed: "folder", toolFetched: "cloud" };
const TICK_MS = 1000;

function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return undefined;
    const timer = setInterval(() => setNow(Date.now()), TICK_MS);
    return () => clearInterval(timer);
  }, [active]);
  return now;
}

function stepIcons(steps: Block[]): IconName[] {
  const out: IconName[] = [];
  for (const step of steps) {
    if (step.kind !== "tool") continue;
    const verb = toolLabel(step.name, step.input).verb;
    const icon = verb ? VERB_ICONS[verb] : undefined;
    if (icon && !out.includes(icon)) out.push(icon);
    if (out.length === 4) break;
  }
  return out;
}

function Step({ block }: { block: Block }) {
  const palette = useTheme();
  switch (block.kind) {
    case "tool":
      return <ToolCard block={block} />;
    case "thinking":
      return block.summary.trim() ? <ThinkingRow summary={block.summary.trim()} /> : null;
    case "text":
      return <Markdown text={block.text.trim()} />;
    case "approval":
      return <Text style={[styles.note, { color: palette.wait }]}>{block.text}</Text>;
    case "error":
      return <Text style={[styles.note, { color: palette.danger }]}>{block.message}</Text>;
    default:
      return null;
  }
}

export function WorkGroupCard({ group }: { group: WorkGroup }) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const [manual, setManual] = useState<boolean | null>(null);
  useEffect(() => setManual(null), [group.live]);
  const open = manual ?? group.live;
  const now = useNow(group.live);
  const end = group.live ? now : group.endedAt;
  const time = durationParts(group.startedAt, end);
  const timeText = time ? (time.minutes > 0 ? t("workMinSec", { m: time.minutes, s: String(time.seconds).padStart(2, "0") }) : t("workSec", { s: time.seconds })) : null;
  const title = group.live ? t("workRunning") : group.files.length > 0 ? t("workDoneFiles", { tools: group.tools, files: group.files.length }) : t("workDone", { tools: group.tools });
  const sub = [group.live ? t("workUsed", { tools: group.tools }) : null, timeText, group.failed > 0 ? t("workFailed", { n: group.failed }) : null].filter(Boolean).join(" · ");
  const icons = group.live ? [] : stepIcons(group.steps);
  const toggle = () => {
    hapticTap();
    animateLayout(reduced);
    setManual(!open);
  };
  return (
    <View style={styles.row}>
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={sub ? `${title}，${sub}` : title}
          accessibilityState={{ expanded: open }}
          onPress={toggle}
          style={({ pressed }) => [styles.head, pressed ? { backgroundColor: palette.fill } : null]}
        >
          {group.live ? (
            <View style={styles.liveLead}>
              <PulseDot color={palette.run} size={7} active />
              {reduced ? null : <ActivityIndicator size="small" color={palette.run} />}
            </View>
          ) : (
            <View style={styles.icons}>
              {(icons.length ? icons : (["box"] as IconName[])).map((name) => (
                <View key={name} style={[styles.iconBox, { backgroundColor: palette.group }]}>
                  <Icon name={name} size={13} color={palette.textMuted} />
                </View>
              ))}
            </View>
          )}
          <View style={styles.headText}>
            <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
              {title}
            </Text>
            {sub ? (
              <Text numberOfLines={1} style={[styles.sub, { color: group.failed > 0 && !group.live ? palette.textMuted : palette.subtle }]}>
                {sub}
              </Text>
            ) : null}
          </View>
          <Icon name={open ? "down" : "right"} size={15} color={palette.subtle} />
        </Pressable>
        {open ? (
          <View style={[styles.body, { borderTopColor: palette.border }]}>
            {group.steps.map((step, index) => (
              <Step key={index} block={step} />
            ))}
          </View>
        ) : null}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { paddingHorizontal: 14, paddingVertical: 4 },
  card: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  head: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, minHeight: 52, paddingVertical: 8 },
  liveLead: { flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 2 },
  icons: { flexDirection: "row", gap: 3 },
  iconBox: { width: 22, height: 22, borderRadius: 7, alignItems: "center", justifyContent: "center" },
  headText: { flex: 1, minWidth: 0 },
  title: { fontSize: 14, fontWeight: "700" },
  sub: { fontSize: 12, marginTop: 2 },
  body: { padding: 10, gap: 6, borderTopWidth: StyleSheet.hairlineWidth },
  note: { fontSize: 13, lineHeight: 18, fontWeight: "600" },
});
