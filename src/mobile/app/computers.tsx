import { Redirect, router } from "expo-router";
import { useEffect } from "react";
import { ActivityIndicator, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { connection, type ComputerSnapshot } from "../src/core/connection.ts";
import { linkKey, useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { Screen } from "../src/ui/Screen.tsx";
import { confirmUnpair } from "../src/ui/settings/confirmUnpair.ts";
import { useAgo } from "../src/ui/useAgo.ts";

function ComputerRow({ computer, removing }: { computer: ComputerSnapshot; removing: boolean }) {
  const t = useText();
  const ago = useAgo();
  const palette = useTheme();
  const name = computer.paired.desktop.name || t("settingsComputer");
  const online = computer.state === "online";
  const connecting = computer.state === "connecting";
  const status = removing ? t("unpairing") : online ? [t(linkKey(computer.link)), computer.latencyMs != null ? `${computer.latencyMs} ms` : null].filter(Boolean).join(" · ") : connecting ? t("homeConnecting") : computer.lastSeenAt ? t("computersLastSeen", { when: ago(computer.lastSeenAt) }) : t("computersNeverSeen");
  const open = () => {
    connection.focus(computer.id);
    router.navigate("/computer");
  };
  const forget = () => !removing && confirmUnpair(t, { id: computer.id, title: t("computersForgetTitle", { name }), online });
  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Pressable accessibilityRole="button" accessibilityLabel={`${name}. ${t("computersOpen")}`} onPress={open} style={({ pressed }) => [styles.main, { opacity: pressed ? 0.7 : 1 }]}>
        <Icon name="laptop" size={22} color={palette.textMuted} />
        <View style={styles.text}>
          <Text numberOfLines={3} style={[styles.name, { color: palette.text }]}>
            {name}
          </Text>
          <View style={styles.statusRow}>
            <View style={[styles.dot, { backgroundColor: online ? palette.success : connecting ? palette.wait : palette.danger }]} />
            <Text numberOfLines={3} style={[styles.status, { color: palette.textMuted }]}>
              {status}
            </Text>
          </View>
        </View>
        <Icon name="right" size={16} color={palette.subtle} />
      </Pressable>
      <Pressable accessibilityRole="button" accessibilityLabel={t("computersForgetLabel", { name })} accessibilityState={{ disabled: removing, busy: removing }} disabled={removing} hitSlop={6} onPress={forget} style={[styles.forget, { borderLeftColor: palette.border, opacity: removing ? 0.5 : 1 }]}>
        {removing ? <ActivityIndicator size="small" color={palette.textMuted} /> : <Icon name="trash" size={18} color={palette.danger} />}
      </Pressable>
    </View>
  );
}

export default function ComputersScreen() {
  const t = useText();
  const palette = useTheme();
  const { computers, demo, forgettingIds } = useConnection();
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  useEffect(() => {
    if (!demo && !computers.length) router.replace("/");
  }, [demo, computers.length]);
  if (demo) return <Redirect href="/" />;
  return (
    <Screen title={t("computersTitle")} onBack={back}>
      <ScrollView contentContainerStyle={styles.body}>
        {computers.map((computer) => (
          <ComputerRow key={computer.id} computer={computer} removing={forgettingIds.includes(computer.id)} />
        ))}
        <Pressable accessibilityRole="button" accessibilityLabel={t("computersAdd")} onPress={() => router.push("/scan")} style={({ pressed }) => [styles.add, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border }]}>
          <Icon name="plus" size={18} color={palette.text} />
          <Text style={[styles.addText, { color: palette.text }]}>{t("computersAdd")}</Text>
        </Pressable>
      </ScrollView>
    </Screen>
  );
}

const styles = StyleSheet.create({
  body: { paddingHorizontal: 16, paddingBottom: 32, gap: 10 },
  card: { flexDirection: "row", alignItems: "stretch", borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  main: { flex: 1, flexDirection: "row", alignItems: "center", gap: 12, paddingLeft: 16, paddingRight: 12, paddingVertical: 14, minWidth: 0, minHeight: 56 },
  text: { flex: 1, minWidth: 0 },
  name: { fontSize: 16, fontWeight: "700" },
  statusRow: { flexDirection: "row", alignItems: "center", gap: 6, marginTop: 3 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  status: { flexShrink: 1, fontSize: 12.5 },
  forget: { minWidth: 54, alignItems: "center", justifyContent: "center", borderLeftWidth: StyleSheet.hairlineWidth },
  add: { flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8, minHeight: 52, paddingVertical: 12, paddingHorizontal: 16, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  addText: { fontSize: 15, fontWeight: "600" },
});
