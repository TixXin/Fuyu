import { Tabs } from "expo-router";
import { useConnection } from "../../src/core/useConnection.ts";
import { useRpc } from "../../src/core/useRpc.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { Icon, type IconName } from "../../src/ui/Icon.tsx";

const icon =
  (name: IconName) =>
  ({ color }: { color: unknown }) => <Icon name={name} size={22} color={String(color)} />;

export default function TabsLayout() {
  const palette = useTheme();
  const t = useText();
  const ready = Boolean(useConnection().paired?.onboarded);
  const approvals = useRpc<{ approvals?: unknown[] }>("approvals.list", undefined, ["approvals.arrived", "approvals.closed"], ready);
  const pending = ready ? (approvals.data?.approvals?.length ?? 0) : 0;
  const hidden = ready ? undefined : { display: "none" as const };
  return (
    <Tabs
      screenOptions={{
        headerShown: false,
        sceneStyle: { backgroundColor: palette.background },
        tabBarStyle: [{ backgroundColor: palette.surface, borderTopColor: palette.border }, hidden],
        tabBarActiveTintColor: palette.text,
        tabBarInactiveTintColor: palette.subtle,
        tabBarLabelStyle: { fontSize: 11, fontWeight: "600" },
        tabBarBadgeStyle: { backgroundColor: palette.wait, color: "#1a1400", fontSize: 11, fontWeight: "700" },
      }}
    >
      <Tabs.Screen name="index" options={{ title: t("tabSessions"), tabBarIcon: icon("chat") }} />
      <Tabs.Screen name="approvals" options={{ title: t("tabApprovals"), tabBarIcon: icon("shield"), tabBarBadge: pending > 0 ? pending : undefined }} />
      <Tabs.Screen name="todos" options={{ title: t("tabTodos"), tabBarIcon: icon("list") }} />
      <Tabs.Screen name="settings" options={{ title: t("tabSettings"), tabBarIcon: icon("gear") }} />
    </Tabs>
  );
}
