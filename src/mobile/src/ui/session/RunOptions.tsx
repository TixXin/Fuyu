import { useState } from "react";
import { Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import type { PromptChoice } from "../../core/promptOptions.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

type Props = { efforts: string[]; models: string[]; choice: PromptChoice; onChange: (choice: PromptChoice) => void };

const EFFORT_KEYS: Record<string, TextKey> = { low: "effortLow", medium: "effortMedium", high: "effortHigh", xhigh: "effortXhigh", max: "effortMax" };

function Chips({ items, value, label, follow, onPick }: { items: string[]; value?: string; label: (item: string) => string; follow: string; onPick: (item?: string) => void }) {
  const palette = useTheme();
  const options: (string | undefined)[] = [undefined, ...items];
  return (
    <View style={styles.chips}>
      {options.map((item) => {
        const on = item === value;
        return (
          <Pressable
            key={item ?? ""}
            accessibilityRole="radio"
            accessibilityState={{ selected: on }}
            onPress={() => onPick(item)}
            style={[styles.chip, { backgroundColor: on ? palette.ink : palette.fill }]}
          >
            <Text style={[styles.chipText, { color: on ? palette.onInk : palette.text }]}>{item === undefined ? follow : label(item)}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}

export function RunOptions({ efforts, models, choice, onChange }: Props) {
  const palette = useTheme();
  const t = useText();
  const [open, setOpen] = useState(false);
  if (efforts.length === 0 && models.length === 0) return null;
  const effortLabel = (item: string) => (EFFORT_KEYS[item] ? t(EFFORT_KEYS[item]) : item);
  const parts = [choice.effort ? effortLabel(choice.effort) : null, choice.model ?? null].filter(Boolean);
  const summary = parts.length > 0 ? parts.join(" · ") : t("sessionRunDefault");
  return (
    <>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t("sessionRunChange", { value: summary })}
        onPress={() => setOpen(true)}
        style={[styles.pill, { backgroundColor: parts.length > 0 ? palette.fill : "transparent", borderColor: palette.border }]}
      >
        <Icon name="gear" size={14} color={palette.textMuted} />
        <Text numberOfLines={1} style={[styles.pillText, { color: parts.length > 0 ? palette.text : palette.textMuted }]}>
          {summary}
        </Text>
      </Pressable>
      <Modal visible={open} transparent animationType="fade" onRequestClose={() => setOpen(false)}>
        <View style={styles.backdrop}>
          <Pressable accessibilityRole="button" accessibilityLabel={t("cancel")} style={StyleSheet.absoluteFill} onPress={() => setOpen(false)} />
          <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <Text accessibilityRole="header" style={[styles.title, { color: palette.text }]}>
              {t("sessionRunTitle")}
            </Text>
            <Text style={[styles.hint, { color: palette.textMuted }]}>{t("sessionRunHint")}</Text>
            <ScrollView style={styles.body} contentContainerStyle={styles.bodyInner}>
              {efforts.length > 0 ? (
                <View style={styles.section}>
                  <Text style={[styles.label, { color: palette.textMuted }]}>{t("sessionRunEffort")}</Text>
                  <Chips items={efforts} value={choice.effort} label={effortLabel} follow={t("sessionRunFollow")} onPick={(effort) => onChange({ ...choice, effort })} />
                </View>
              ) : null}
              {models.length > 0 ? (
                <View style={styles.section}>
                  <Text style={[styles.label, { color: palette.textMuted }]}>{t("sessionRunModel")}</Text>
                  <Chips items={models} value={choice.model} label={(item) => item} follow={t("sessionRunFollow")} onPick={(model) => onChange({ ...choice, model })} />
                </View>
              ) : null}
            </ScrollView>
            <Pressable accessibilityRole="button" onPress={() => setOpen(false)} style={[styles.done, { backgroundColor: palette.ink }]}>
              <Text style={[styles.doneText, { color: palette.onInk }]}>{t("sessionRunDone")}</Text>
            </Pressable>
          </View>
        </View>
      </Modal>
    </>
  );
}

const styles = StyleSheet.create({
  pill: { alignSelf: "flex-start", flexDirection: "row", alignItems: "center", gap: 5, maxWidth: "100%", height: 28, paddingHorizontal: 10, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth },
  pillText: { fontSize: 12.5, fontWeight: "600", flexShrink: 1 },
  backdrop: { flex: 1, justifyContent: "flex-end", padding: 12, backgroundColor: "rgba(0,0,0,0.35)" },
  card: { borderRadius: 26, borderWidth: StyleSheet.hairlineWidth, padding: 20, gap: 8, maxHeight: "80%" },
  title: { fontSize: 19, fontWeight: "800" },
  hint: { fontSize: 13.5, lineHeight: 19 },
  body: { flexGrow: 0 },
  bodyInner: { gap: 16, paddingVertical: 8 },
  section: { gap: 8 },
  label: { fontSize: 12.5, fontWeight: "700" },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  chip: { minHeight: 36, paddingHorizontal: 14, borderRadius: 18, alignItems: "center", justifyContent: "center" },
  chipText: { fontSize: 14, fontWeight: "600" },
  done: { height: 48, borderRadius: 24, alignItems: "center", justifyContent: "center", marginTop: 4 },
  doneText: { fontSize: 16, fontWeight: "600" },
});
