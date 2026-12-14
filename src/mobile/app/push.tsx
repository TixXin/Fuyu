import { router, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useRef } from "react";
import { ActivityIndicator, Alert, StyleSheet, Text, View } from "react-native";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { parsePushTarget, planOpen, type OpenPlan } from "../src/push/deepLink.ts";
import { pushController } from "../src/push/index.ts";
import { font, space } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";

const ONLINE_WAIT_MS = 8000;

export default function PushScreen() {
  const palette = useTheme();
  const t = useText();
  const params = useLocalSearchParams();
  const snap = useConnection();
  const target = parsePushTarget(params);
  const computer = snap.computers.find((item) => item.id === target?.desktopId);
  const online = computer?.state === "online";
  const epoch = computer?.epoch ?? 0;
  const done = useRef(false);
  const waited = useRef(false);
  const latest = useRef({ target, paired: Boolean(computer), t });
  latest.current = { target, paired: Boolean(computer), t };
  const targetKey = JSON.stringify(target);

  const finish = useCallback((plan: OpenPlan) => {
    if (done.current) return;
    done.current = true;
    const text = latest.current.t;
    if (plan.route === "home") router.replace("/");
    else if (plan.route === "session") {
      const session = { pathname: "/session", params: plan.params } as const;
      if (router.canGoBack()) router.replace(session);
      else {
        router.replace("/");
        router.push(session);
      }
    }
    else {
      router.replace("/approvals");
      if (plan.notice === "handled") Alert.alert(text("pushHandledTitle"), text("pushHandledBody"));
      if (plan.notice === "offline") Alert.alert(text("pushOfflineTitle"), text("pushOfflineBody"));
    }
  }, []);

  useEffect(() => {
    if (done.current || !snap.loaded) return;
    if (snap.demo) return finish({ route: "home" });
    const { target: current, paired } = latest.current;
    if (!current || !paired || current.screen !== "approval") return finish(planOpen(current, { paired, online: false, waiting: null }));
    if (!online) return;
    void pushController.fetchPending(current.desktopId).then((waiting) => {
      if (waiting) finish(planOpen(current, { paired, online: true, waiting }));
    });
  }, [snap.loaded, snap.demo, online, epoch, targetKey, finish]);

  useEffect(() => {
    if (!snap.loaded || waited.current || latest.current.target?.screen !== "approval") return;
    waited.current = true;
    const timer = setTimeout(() => finish(planOpen(latest.current.target, { paired: latest.current.paired, online: false, waiting: null })), ONLINE_WAIT_MS);
    return () => clearTimeout(timer);
  }, [snap.loaded, finish]);

  return (
    <View style={[styles.wrap, { backgroundColor: palette.background }]}>
      <ActivityIndicator color={palette.textMuted} />
      <Text accessibilityRole="header" style={{ color: palette.textMuted, fontSize: font.body }}>{t("pushOpening")}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { flex: 1, alignItems: "center", justifyContent: "center", gap: space.md },
});
