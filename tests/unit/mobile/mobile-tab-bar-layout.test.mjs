import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import vm from "node:vm";
import ts from "typescript";
import { FONT_SCALE_CAPSULE } from "../../../src/mobile/src/ui/fontScale.ts";

const LAYOUT_PATH = path.resolve("src/mobile/app/(tabs)/_layout.tsx");
const DEFAULT_NAV_TAB_BAR_HEIGHT = 49;
const NAV_BUTTON_VERTICAL_PADDING = 10;

function flattenStyle(style) {
  const out = {};
  const visit = (item) => {
    if (!item) return;
    if (Array.isArray(item)) {
      for (const child of item) visit(child);
      return;
    }
    if (typeof item === "object") {
      Object.assign(out, item);
    }
  };
  visit(style);
  return out;
}

function renderTabsLayout({ bottomInset = 0, fontScale = 1, width = 390, height = 844, os = "android", paired = true } = {}) {
  const source = readFileSync(LAYOUT_PATH, "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      jsx: ts.JsxEmit.ReactJSX,
      esModuleInterop: true,
    },
    fileName: LAYOUT_PATH,
  });

  const Tabs = Object.assign(
    function Tabs(props) {
      return { type: "Tabs", props };
    },
    {
      Screen(props) {
        return { type: "Tabs.Screen", props };
      },
    },
  );
  const View = function View(props) {
    return { type: "View", props };
  };
  const Text = function Text(props) {
    return { type: "Text", props };
  };
  const Icon = function Icon(props) {
    return { type: "Icon", props };
  };

  const jsx = (type, props) => ({ type, props });

  const modules = {
    "react/jsx-runtime": { jsx, jsxs: jsx, Fragment: "Fragment" },
    "expo-router": { Tabs },
    "react-native": {
      Platform: { OS: os, select: (map) => map[os] ?? map.default },
      StyleSheet: { create: (styles) => styles, flatten: flattenStyle },
      Text,
      View,
      useWindowDimensions: () => ({ width, height, scale: 3, fontScale }),
    },
    "react-native-safe-area-context": {
      useSafeAreaInsets: () => ({ top: 0, right: 0, bottom: bottomInset, left: 0 }),
    },
    "../../src/core/useConnection.ts": {
      useConnection: () => ({ paired: paired ? { onboarded: true } : null }),
    },
    "../../src/i18n/useText.ts": {
      useText: () => (key) => ({
        tabSessions: "会话",
        tabApprovals: "审批",
        tabClipboard: "剪贴板",
        tabComputer: "电脑",
        tabSettings: "设置",
      })[key] ?? key,
    },
    "../../src/theme/useTheme.ts": {
      useTheme: () => ({
        background: "#000",
        surface: "#111",
        border: "#222",
        text: "#fff",
        subtle: "#888",
        fill: "#333",
        wait: "#fc0",
      }),
    },
    "../../src/ui/approvals/useApprovals.ts": {
      useApprovals: () => ({ list: { data: [] }, approvals: [] }),
    },
    "../../src/ui/fontScale.ts": { FONT_SCALE_CAPSULE },
    "../../src/ui/haptics.ts": { hapticTap: () => {} },
    "../../src/ui/Icon.tsx": { Icon },
    "../../src/ui/useStatusAnnouncements.ts": { useApprovalAnnouncements: () => {} },
  };

  const exportsObj = {};
  const moduleObj = { exports: exportsObj };
  const customRequire = (specifier) => {
    if (specifier in modules) return modules[specifier];
    throw new Error(`Unexpected module import in TabsLayout test: ${specifier}`);
  };
  vm.runInNewContext(outputText, { require: customRequire, module: moduleObj, exports: exportsObj });
  const TabsLayout = moduleObj.exports.default;
  const tree = TabsLayout();
  const screenOptions = tree.props.screenOptions;
  const screens = (Array.isArray(tree.props.children) ? tree.props.children : [tree.props.children]).filter(Boolean);
  const tabBarStyle = flattenStyle(screenOptions.tabBarStyle);
  const tabBarItemStyle = flattenStyle(screenOptions.tabBarItemStyle);
  const tabBarLabelStyle = flattenStyle(screenOptions.tabBarLabelStyle);

  const firstScreen = screens[0];
  const iconElement = firstScreen.props.options.tabBarIcon({ color: "#fff", focused: true });
  const iconTree = typeof iconElement.type === "function" ? iconElement.type(iconElement.props) : iconElement;
  const iconStyle = flattenStyle(iconTree.props.style);

  let labelProps = null;
  if (typeof screenOptions.tabBarLabel === "function") {
    const labelElement = screenOptions.tabBarLabel({
      focused: true,
      color: "#fff",
      position: "below-icon",
      children: "Approvals",
    });
    const labelTree = typeof labelElement.type === "function" ? labelElement.type(labelElement.props) : labelElement;
    labelProps = {
      ...labelTree.props,
      style: flattenStyle(labelTree.props.style),
    };
  }

  return { screenOptions, screens, tabBarStyle, tabBarItemStyle, tabBarLabelStyle, iconStyle, labelProps };
}

function measureContentFit(rendered, { bottomInset, fontScale }) {
  const paddingTop = typeof rendered.tabBarStyle.paddingTop === "number" ? rendered.tabBarStyle.paddingTop : 0;
  const paddingBottom =
    typeof rendered.tabBarStyle.paddingBottom === "number" ? rendered.tabBarStyle.paddingBottom : bottomInset;
  const totalHeight =
    typeof rendered.tabBarStyle.height === "number"
      ? rendered.tabBarStyle.height
      : DEFAULT_NAV_TAB_BAR_HEIGHT + bottomInset;
  const itemPaddingVertical =
    typeof rendered.tabBarItemStyle.paddingVertical === "number"
      ? rendered.tabBarItemStyle.paddingVertical * 2
      : typeof rendered.tabBarItemStyle.padding === "number"
        ? rendered.tabBarItemStyle.padding * 2
        : 0;
  const iconHeight = typeof rendered.iconStyle.height === "number" ? rendered.iconStyle.height : 28;
  const labelStyle = rendered.labelProps ? rendered.labelProps.style : rendered.tabBarLabelStyle;
  const labelFontSize = typeof labelStyle.fontSize === "number" ? labelStyle.fontSize : 11;
  const labelMarginTop = typeof labelStyle.marginTop === "number" ? labelStyle.marginTop : 0;
  const effectiveScale = rendered.labelProps?.allowFontScaling === false ? 1 : Math.max(1, fontScale);
  const baseLineHeight =
    typeof labelStyle.lineHeight === "number" ? labelStyle.lineHeight : Math.ceil(labelFontSize * 1.45);
  const scaledLabelHeight = Math.ceil(baseLineHeight * effectiveScale);
  const requiredContentHeight =
    itemPaddingVertical + NAV_BUTTON_VERTICAL_PADDING + iconHeight + labelMarginTop + scaledLabelHeight;
  const availableContentHeight = totalHeight - paddingTop - paddingBottom;
  return {
    totalHeight,
    paddingTop,
    paddingBottom,
    requiredContentHeight,
    availableContentHeight,
    labelFontSize,
    scaledLabelHeight,
    effectiveScale,
  };
}

test("Android gesture navigation (zero or tiny bottom inset) fits icon and label without bottom clipping", () => {
  for (const bottomInset of [0, 2, 4]) {
    const rendered = renderTabsLayout({ bottomInset, fontScale: 1, width: 390, os: "android" });
    const fit = measureContentFit(rendered, { bottomInset, fontScale: 1 });
    assert.ok(
      typeof rendered.tabBarStyle.height === "number",
      `expected explicit tabBarStyle.height for bottomInset=${bottomInset}`,
    );
    assert.ok(
      fit.availableContentHeight >= fit.requiredContentHeight,
      `bottomInset=${bottomInset}: available ${fit.availableContentHeight} < required ${fit.requiredContentHeight}`,
    );
    assert.ok(fit.paddingBottom >= Math.max(bottomInset, 6), `bottomInset=${bottomInset}: bottom breathing space too small (${fit.paddingBottom})`);
  }
});

test("Android 3-button navigation preserves the full bottom inset below tab labels", () => {
  const rendered = renderTabsLayout({ bottomInset: 48, fontScale: 1, width: 390, os: "android" });
  const fit = measureContentFit(rendered, { bottomInset: 48, fontScale: 1 });
  assert.equal(fit.paddingBottom, 48);
  assert.ok(fit.availableContentHeight >= fit.requiredContentHeight);
});

test("Maximum Android system font scale caps label growth and expands tab bar height without clipping or wrapping", () => {
  const rendered = renderTabsLayout({ bottomInset: 0, fontScale: 2.35, width: 390, os: "android" });
  assert.ok(rendered.labelProps, "expected custom single-line tabBarLabel renderer");
  assert.equal(rendered.labelProps.numberOfLines, 1);
  assert.equal(rendered.labelProps.style.includeFontPadding, false);
  const fit = measureContentFit(rendered, { bottomInset: 0, fontScale: 2.35 });
  assert.ok(
    fit.availableContentHeight >= fit.requiredContentHeight,
    `large font: available ${fit.availableContentHeight} < required ${fit.requiredContentHeight}`,
  );
  const normal = measureContentFit(renderTabsLayout({ bottomInset: 0, fontScale: 1, width: 390, os: "android" }), {
    bottomInset: 0,
    fontScale: 1,
  });
  assert.ok(fit.totalHeight > normal.totalHeight, "tab bar height should grow with font scale");
  assert.ok(fit.labelFontSize > normal.labelFontSize, "label should grow with the system font size");
  assert.ok(
    fit.labelFontSize * fit.effectiveScale <= normal.labelFontSize * FONT_SCALE_CAPSULE,
    `label grows past the ${FONT_SCALE_CAPSULE}x cap: ${fit.labelFontSize * fit.effectiveScale}`,
  );
});

test("Narrow screens keep labels on a single line with tighter horizontal padding and compact font size", () => {
  const rendered = renderTabsLayout({ bottomInset: 0, fontScale: 1.5, width: 320, os: "android" });
  assert.ok(rendered.labelProps);
  assert.equal(rendered.labelProps.numberOfLines, 1);
  assert.equal(rendered.labelProps.ellipsizeMode, "tail");
  assert.equal(rendered.labelProps.adjustsFontSizeToFit, true);
  assert.ok(
    typeof rendered.tabBarItemStyle.paddingHorizontal === "number" && rendered.tabBarItemStyle.paddingHorizontal <= 2,
    `expected compact horizontal item padding on narrow screen, got ${rendered.tabBarItemStyle.paddingHorizontal}`,
  );
  assert.ok(rendered.labelProps.style.fontSize <= 10 * FONT_SCALE_CAPSULE, `expected compact font size on 320dp screen, got ${rendered.labelProps.style.fontSize}`);
  const fit = measureContentFit(rendered, { bottomInset: 0, fontScale: 1.5 });
  assert.ok(fit.availableContentHeight >= fit.requiredContentHeight);
});

test("iOS keeps its home-indicator bottom inset and avoids clipping while hiding tab bar before onboarding", () => {
  const rendered = renderTabsLayout({ bottomInset: 34, fontScale: 1, width: 393, os: "ios" });
  const fit = measureContentFit(rendered, { bottomInset: 34, fontScale: 1 });
  assert.equal(fit.paddingBottom, 34);
  assert.ok(fit.availableContentHeight >= fit.requiredContentHeight);

  const hidden = renderTabsLayout({ bottomInset: 0, fontScale: 1, width: 390, os: "android", paired: false });
  assert.equal(hidden.tabBarStyle.display, "none");
});

test("Approval count stays inside the navigator's fixed-height badge at the largest system font", () => {
  const NAVIGATOR_BADGE_LINE_HEIGHT = 17;
  const rendered = renderTabsLayout({ fontScale: 2, width: 390, os: "android" });
  const { tabBarAllowFontScaling, tabBarBadgeStyle } = rendered.screenOptions;
  const drawn = tabBarBadgeStyle.fontSize * (tabBarAllowFontScaling === false ? 1 : 2);
  assert.ok(drawn <= NAVIGATOR_BADGE_LINE_HEIGHT, `badge text ${drawn} is taller than ${NAVIGATOR_BADGE_LINE_HEIGHT}`);
  assert.ok(drawn > renderTabsLayout({ fontScale: 1 }).screenOptions.tabBarBadgeStyle.fontSize, "badge should still grow with the system font size");
});
