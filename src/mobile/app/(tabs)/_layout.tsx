import { Tabs } from "expo-router";
import { useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useApprovals } from "../../src/ui/approvals/useApprovals.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { Icon, type IconName } from "../../src/ui/Icon.tsx";
import { useApprovalAnnouncements } from "../../src/ui/useStatusAnnouncements.ts";

const icon =
  (name: IconName) =>
  ({ color }: { color: unknown }) => <Icon name={name} size={22} color={String(color)} />;

export default function TabsLayout() {
  const palette = useTheme();
  const t = useText();
  const ready = Boolean(useConnection().paired?.onboarded);
  const { list, approvals } = useApprovals();
  useApprovalAnnouncements(ready, list.data !== null, approvals);
  const pending = ready ? approvals.length : 0;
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
      <Tabs.Screen name="clipboard" options={{ title: t("tabClipboard"), tabBarIcon: icon("clip") }} />
      <Tabs.Screen name="computer" options={{ title: t("tabComputer"), tabBarIcon: icon("laptop") }} />
      <Tabs.Screen name="settings" options={{ title: t("tabSettings"), tabBarIcon: icon("gear") }} />
    </Tabs>
  );
}
