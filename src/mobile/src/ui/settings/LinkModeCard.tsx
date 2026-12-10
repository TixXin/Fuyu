import { router } from "expo-router";
import { Fragment } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { connection } from "../../core/connection.ts";
import type { LinkMode } from "../../core/selfHost.ts";
import { useConnection } from "../../core/useConnection.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

type Option = { mode: LinkMode | "hosted"; title: TextKey; hint: TextKey };

const OPTIONS: Option[] = [
  { mode: "auto", title: "modeAuto", hint: "modeAutoHint" },
  { mode: "direct", title: "modeDirect", hint: "modeDirectHint" },
  { mode: "selfHost", title: "modeSelfHost", hint: "modeSelfHostHint" },
  { mode: "hosted", title: "modeHosted", hint: "modeHostedHint" },
];

export function LinkModeCard() {
  const palette = useTheme();
  const t = useText();
  const settings = useConnection().linkSettings;

  const choose = (mode: Option["mode"]) => {
    if (mode === "hosted") return;
    if (mode === "selfHost") {
      router.push("/self-host");
      return;
    }
    if (mode !== settings.mode) void connection.setLinkSettings({ ...settings, mode });
  };

  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      {OPTIONS.map((option, index) => {
        const chosen = option.mode === settings.mode;
        const disabled = option.mode === "hosted";
        const hint = option.mode === "selfHost" && settings.relayUrl ? settings.relayUrl : t(option.hint);
        return (
          <Fragment key={option.mode}>
            {index ? <View style={[styles.divider, { backgroundColor: palette.border }]} /> : null}
            <Pressable
              accessibilityRole="radio"
              accessibilityState={{ checked: chosen, disabled }}
              disabled={disabled}
              onPress={() => choose(option.mode)}
              style={[styles.row, disabled ? styles.dim : null]}
            >
              <View style={[styles.dot, { borderColor: chosen ? palette.ink : palette.subtle }]}>{chosen ? <View style={[styles.fill, { backgroundColor: palette.ink }]} /> : null}</View>
              <View style={styles.main}>
                <Text style={[styles.title, { color: palette.text }]}>{t(option.title)}</Text>
                <Text numberOfLines={2} style={[styles.hint, { color: palette.textMuted }]}>
                  {hint}
                </Text>
              </View>
              {option.mode === "selfHost" ? <Icon name="right" size={16} color={palette.subtle} /> : null}
            </Pressable>
          </Fragment>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: space.lg, paddingVertical: space.xs },
  row: { flexDirection: "row", alignItems: "center", gap: space.md, paddingVertical: space.md },
  dim: { opacity: 0.45 },
  dot: { width: 20, height: 20, borderRadius: 10, borderWidth: 1.5, alignItems: "center", justifyContent: "center" },
  fill: { width: 10, height: 10, borderRadius: 5 },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: font.body },
  hint: { fontSize: font.caption, marginTop: 2, lineHeight: 17 },
  divider: { height: StyleSheet.hairlineWidth, marginLeft: 32 },
});
