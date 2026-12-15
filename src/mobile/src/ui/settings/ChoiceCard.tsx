import { Fragment, type ReactNode } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { hapticSelect } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

export type Choice<K extends string> = { key: K; title: string; hint?: string; disabled?: boolean; more?: boolean; lead?: ReactNode };

export function ChoiceCard<K extends string>({ choices, value, onChoose }: { choices: Choice<K>[]; value: K; onChoose: (key: K) => void }) {
  const palette = useTheme();
  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      {choices.map((choice, index) => {
        const chosen = choice.key === value;
        return (
          <Fragment key={choice.key}>
            {index ? <View style={[styles.divider, { backgroundColor: palette.border }]} /> : null}
            <Pressable
              accessibilityRole="radio"
              accessibilityLabel={choice.hint ? `${choice.title}, ${choice.hint}` : choice.title}
              accessibilityState={{ checked: chosen, disabled: choice.disabled }}
              disabled={choice.disabled}
              onPress={() => {
                if (!chosen) hapticSelect();
                onChoose(choice.key);
              }}
              style={[styles.row, choice.disabled ? styles.dim : null]}
            >
              <View style={[styles.dot, { borderColor: chosen ? palette.ink : palette.subtle }]}>{chosen ? <View style={[styles.fill, { backgroundColor: palette.ink }]} /> : null}</View>
              {choice.lead ?? null}
              <View style={styles.main}>
                <Text style={[styles.title, { color: palette.text }]}>{choice.title}</Text>
                {choice.hint ? (
                  <Text style={[styles.hint, { color: palette.textMuted }]}>
                    {choice.hint}
                  </Text>
                ) : null}
              </View>
              {choice.more ? <Icon name="right" size={16} color={palette.subtle} /> : null}
            </Pressable>
          </Fragment>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: space.lg, paddingVertical: space.xs },
  row: { flexDirection: "row", alignItems: "center", gap: space.md, minHeight: 48, paddingVertical: space.md },
  dim: { opacity: 0.45 },
  dot: { width: 20, height: 20, borderRadius: 10, borderWidth: 1.5, alignItems: "center", justifyContent: "center" },
  fill: { width: 10, height: 10, borderRadius: 5 },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: font.body },
  hint: { fontSize: font.caption, marginTop: 2, lineHeight: 17 },
  divider: { height: StyleSheet.hairlineWidth, marginLeft: 32 },
});
