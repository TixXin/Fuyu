import { Tabs } from "expo-router";
import { StyleSheet, Text, View, useWindowDimensions } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { useApprovals } from "../../src/ui/approvals/useApprovals.ts";
import { FONT_SCALE_CAPSULE } from "../../src/ui/fontScale.ts";
import { hapticTap } from "../../src/ui/haptics.ts";
import { Icon, type IconName } from "../../src/ui/Icon.tsx";
import { useApprovalAnnouncements } from "../../src/ui/useStatusAnnouncements.ts";

const TAB_BAR_PADDING_TOP = 4;
const TAB_BAR_MIN_BOTTOM_INSET = 6;
const NAV_BUTTON_PADDING_VERTICAL = 5;
const TAB_ICON_HEIGHT = 28;
const TAB_LABEL_MARGIN_TOP = 1;
const TAB_LABEL_FONT_SIZE = 11;
const TAB_LABEL_NARROW_FONT_SIZE = 10;
const TAB_LABEL_LINE_HEIGHT = 16;
const TAB_LABEL_NARROW_LINE_HEIGHT = 15;
const TAB_BADGE_FONT_SIZE = 11;
const NARROW_SCREEN_WIDTH = 360;

function computeTabBarLayout(bottomInset: number, fontScale: number, width: number) {
  const safeBottom = Number.isFinite(bottomInset) ? Math.max(0, bottomInset) : 0;
  const paddingBottom = Math.max(safeBottom, TAB_BAR_MIN_BOTTOM_INSET);
  const clampedScale = Number.isFinite(fontScale) ? Math.min(FONT_SCALE_CAPSULE, Math.max(1, fontScale)) : 1;
  const narrow = Number.isFinite(width) && width > 0 && width < NARROW_SCREEN_WIDTH;
  const labelFontSize = (narrow ? TAB_LABEL_NARROW_FONT_SIZE : TAB_LABEL_FONT_SIZE) * clampedScale;
  const labelLineHeight = Math.ceil((narrow ? TAB_LABEL_NARROW_LINE_HEIGHT : TAB_LABEL_LINE_HEIGHT) * clampedScale);
  const contentHeight =
    TAB_BAR_PADDING_TOP + NAV_BUTTON_PADDING_VERTICAL * 2 + TAB_ICON_HEIGHT + TAB_LABEL_MARGIN_TOP + labelLineHeight;
  return {
    height: contentHeight + paddingBottom,
    paddingBottom,
    labelFontSize,
    labelLineHeight,
    badgeFontSize: TAB_BADGE_FONT_SIZE * clampedScale,
    itemPaddingHorizontal: narrow ? 2 : 4,
  };
}

function TabIcon({ name, color, focused, fill }: { name: IconName; color: string; focused: boolean; fill: string }) {
  return (
    <View style={[styles.iconPill, focused ? { backgroundColor: fill } : null]}>
      <Icon name={name} size={20} color={color} />
    </View>
  );
}

export default function TabsLayout() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const { fontScale, width } = useWindowDimensions();
  const layout = computeTabBarLayout(insets.bottom, fontScale, width);
  const ready = Boolean(useConnection().paired?.onboarded);
  const { list, approvals } = useApprovals();
  useApprovalAnnouncements(ready, list.data !== null, approvals);
  const pending = ready ? approvals.length : 0;
  const hidden = ready ? undefined : { display: "none" as const };
  const icon =
    (name: IconName) =>
    ({ color, focused }: { color: unknown; focused: boolean }) => (
      <TabIcon name={name} color={String(color)} focused={focused} fill={palette.fill} />
    );

  return (
    <Tabs
      screenListeners={{ tabPress: () => hapticTap() }}
      screenOptions={{
        headerShown: false,
        sceneStyle: { backgroundColor: palette.background },
        tabBarStyle: [
          {
            backgroundColor: palette.surface,
            borderTopColor: palette.border,
            height: layout.height,
            paddingTop: TAB_BAR_PADDING_TOP,
            paddingBottom: layout.paddingBottom,
          },
          hidden,
        ],
        tabBarItemStyle: {
          paddingVertical: 0,
          paddingHorizontal: layout.itemPaddingHorizontal,
        },
        tabBarActiveTintColor: palette.text,
        tabBarInactiveTintColor: palette.subtle,
        tabBarLabel: ({ color, children, position }) => (
          <Text
            numberOfLines={1}
            ellipsizeMode="tail"
            adjustsFontSizeToFit
            minimumFontScale={0.85}
            allowFontScaling={false}
            style={[
              styles.label,
              position === "beside-icon" ? styles.labelBeside : styles.labelBelow,
              { color, fontSize: layout.labelFontSize, lineHeight: layout.labelLineHeight },
            ]}
          >
            {children}
          </Text>
        ),
        tabBarAllowFontScaling: false,
        tabBarBadgeStyle: { backgroundColor: palette.wait, color: "#1a1400", fontSize: layout.badgeFontSize, fontWeight: "700" },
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

const styles = StyleSheet.create({
  iconPill: { width: 42, height: TAB_ICON_HEIGHT, borderRadius: 14, alignItems: "center", justifyContent: "center" },
  label: { fontWeight: "600", textAlign: "center", includeFontPadding: false, maxWidth: "100%" },
  labelBelow: { marginTop: TAB_LABEL_MARGIN_TOP },
  labelBeside: { marginStart: 5 },
});
