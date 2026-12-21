import type { MarketCatalogPlugin, MarketCatalogSnapshot, MarketPluginDetails, MarketVersionCandidate, PluginInstallConfirmation } from "@fuyu/plugin-services";
import type { SettingsPluginMarketText } from "../../../src/desktop/ui/i18n/sections/settings/pluginMarket";
import type { PluginMarketViewProps } from "../../../src/desktop/ui/windows/settings/PluginMarketView";
import { ICON_SVG, RSS_DETAILS, UPDATED_AT } from "./pluginMarketFixtures";

export function checkUnifiedCardLayout(
  stage: ParentNode,
  check: (condition: unknown, message: string) => void,
) {
  const cardNodes = [...stage.querySelectorAll<HTMLElement>("[data-market-section='fresh'] .market-card")];
  check(cardNodes.length > 0, "Curated browse lists cards to check uniform layout");
  const iconSizes = cardNodes.map((node) => {
    const box = node.querySelector<HTMLElement>(".market-card__head .plugin-icon")?.getBoundingClientRect();
    return box ? `${Math.round(box.width)}x${Math.round(box.height)}` : "missing";
  });
  check(
    iconSizes.every((size) => size === "40x40"),
    `Every market card icon sits in a uniform 40x40 frame (got ${iconSizes.join(", ")})`,
  );
  check(
    cardNodes.every((node) => {
      const desc = node.querySelector<HTMLElement>(".market-card__desc");
      const tags = node.querySelector<HTMLElement>("[data-market-tags]");
      const sub = node.querySelector<HTMLElement>(".market-card__sub");
      return Boolean(desc && tags && sub && tags.querySelector("[data-market-tag='category']"));
    }),
    "Every market card keeps a uniform subtitle, two-line description slot, and structured footer tag strip",
  );
}

export function checkDetailLead(
  modalNode: HTMLElement,
  text: SettingsPluginMarketText,
  check: (condition: unknown, message: string) => void,
) {
  const lead = modalNode.querySelector<HTMLElement>("[data-market-detail-lead]");
  const sourceTag = modalNode.querySelector<HTMLElement>("[data-detail-tag='source']");
  const categoryTag = modalNode.querySelector<HTMLElement>("[data-detail-tag='category']");
  const networkTag = modalNode.querySelector<HTMLElement>("[data-detail-tag='network']");
  check(
    Boolean(lead && lead.querySelector(".market-detail__summary")?.textContent?.trim() && sourceTag?.textContent === text.detail.official && categoryTag && networkTag?.textContent === text.card.network),
    "The detail header leads with a uniform summary and structured source, category, and network tags",
  );
}

const DAY = 24 * 60 * 60 * 1000;
const loc = (zh: string, en: string) => ({ "zh-CN": zh, en });
const caps = (more: Partial<PluginInstallConfirmation> = {}): PluginInstallConfirmation => ({
  unreviewed: false,
  network: [],
  nodeApis: [],
  provides: [],
  replaces: [],
  slots: ["island.page/v1"],
  ...more,
});
const ver = (version: string, publishedAt: string, confirmation: Partial<PluginInstallConfirmation> = {}): MarketVersionCandidate => ({
  version,
  sha256: "d".repeat(64),
  size: 64_512,
  publishedAt,
  confirmation: caps(confirmation),
});

function discoverySnapshot(now: number): MarketCatalogSnapshot {
  const ago = (days: number) => new Date(now - days * DAY).toISOString();
  const baseConfirm: Partial<PluginInstallConfirmation> = {
    official: true,
    provides: ["fuyu.desktop-widgets/v1"],
    inject: { required: ["desktop.canvas/v1", "settings.kv/v1"], optional: ["settings"] },
    permissions: ["desktop:layout", "desktop:media", "settings:desktop-widgets"],
    slots: ["settings.section/v1"],
  };
  const plugins: MarketCatalogPlugin[] = [
    {
      name: "@fuyu/devices",
      official: true,
      publisher: { github: "TixXin", official: true },
      displayName: loc("设备配对", "Device pairing"),
      description: loc("让两台电脑互相认出来", "Lets two computers recognize each other"),
      categories: ["utilities"],
      icon: ICON_SVG,
      firstPublishedAt: ago(55),
      installedVersion: null,
      enabled: false,
      source: null,
      revoked: false,
      blocked: null,
      install: ver("1.0.0", ago(55), { official: true }),
      manual: null,
      autoUpdate: null,
    },
    {
      name: "@a/2fa",
      official: false,
      curation: { tier: "verified", reviewedBy: "TixXin" },
      publisher: { github: "abramovathekla621", official: false },
      displayName: loc("2FA 验证码", "2FA authenticator"),
      description: loc("纯离线 TOTP/HOTP 验证码管理", "Offline TOTP and HOTP codes"),
      categories: ["utilities"],
      slots: ["island.page/v1", "desktop.widget/v1"],
      icon: ICON_SVG,
      firstPublishedAt: ago(4),
      installedVersion: null,
      enabled: false,
      source: null,
      revoked: false,
      blocked: null,
      install: ver("0.1.4", ago(4), { slots: ["island.page/v1", "desktop.widget/v1"] }),
      manual: null,
      autoUpdate: null,
    },
    {
      name: "@fuyu/mobile-bridge",
      official: true,
      publisher: { github: "TixXin", official: true },
      displayName: loc("手机远控", "Mobile remote"),
      description: loc("在手机上查看会话并远程审批", "Check sessions and approve on your phone"),
      categories: ["productivity"],
      icon: ICON_SVG,
      firstPublishedAt: ago(40),
      installedVersion: null,
      enabled: false,
      source: null,
      revoked: false,
      blocked: null,
      install: ver("0.38.0", ago(0.6), { official: true }),
      manual: null,
      autoUpdate: null,
    },
    {
      name: "@fuyu/system-monitor",
      official: true,
      publisher: { github: "TixXin", official: true },
      displayName: loc("系统监控", "System monitor"),
      description: loc("在岛上查看 CPU、内存与网速", "CPU, memory, and network speed on the island"),
      categories: ["utilities"],
      icon: ICON_SVG,
      firstPublishedAt: ago(45),
      installedVersion: "1.4.0",
      enabled: true,
      source: "market",
      revoked: false,
      blocked: null,
      install: ver("1.4.0", ago(0.5), { official: true }),
      manual: null,
      autoUpdate: null,
    },
    {
      name: "@fuyu/weather",
      official: true,
      publisher: { github: "TixXin", official: true },
      displayName: loc("天气", "Weather"),
      description: loc("岛上和桌面上的实时天气与降雨提醒", "Live weather on the island and desktop"),
      categories: ["information"],
      slots: ["island.page/v1", "island.widget/v1"],
      icon: ICON_SVG,
      firstPublishedAt: ago(50),
      installedVersion: "1.9.1",
      enabled: true,
      source: "market",
      revoked: false,
      blocked: null,
      install: ver("1.10.0", ago(0.4), { official: true, network: ["api.open-meteo.com"], slots: ["island.page/v1", "island.widget/v1"] }),
      manual: ver("1.10.0", ago(0.4), { official: true, network: ["api.open-meteo.com"], slots: ["island.page/v1", "island.widget/v1"] }),
      autoUpdate: ver("1.10.0", ago(0.4), { official: true, network: ["api.open-meteo.com"], slots: ["island.page/v1", "island.widget/v1"] }),
    },
    {
      name: "@fuyu/base-desktop-widgets",
      official: true,
      publisher: { github: "TixXin", official: true },
      displayName: loc("桌面组件", "Desktop widgets"),
      description: loc("把浮屿与插件小组件固定在桌面壁纸上方，支持多屏布局、材质外观与布局预设。", "Pin Fuyu and plugin widget cards onto your desktop wallpaper with multi-display layouts and presets."),
      categories: ["utilities", "productivity"],
      keywords: ["桌面组件", "桌面小组件", "desktop widgets", "desktop canvas"],
      slots: ["settings.section/v1"],
      icon: ICON_SVG,
      firstPublishedAt: ago(0.2),
      installedVersion: "1.0.0",
      enabled: true,
      source: "market",
      pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: "stage1-verified" },
      revoked: false,
      blocked: null,
      install: ver("1.0.0", ago(0.2), baseConfirm),
      manual: null,
      autoUpdate: null,
    },
  ];
  return {
    plugins,
    installed: [
      { id: "@fuyu/base-desktop-widgets", version: "1.0.0", source: "market", enabled: true, pendingBuiltinMigration: { builtinId: "desktop-widgets", phase: "stage1-verified" }, reach: { slots: ["settings.section/v1"], services: ["desktop.canvas/v1"], config: false } },
      { id: "@fuyu/system-monitor", version: "1.4.0", source: "market", enabled: true, reach: { slots: ["island.page/v1"], services: [], config: true } },
      { id: "@fuyu/weather", version: "1.9.1", source: "market", enabled: true, reach: { slots: ["island.page/v1", "island.widget/v1"], services: [], config: true } },
    ],
    marketSince: ago(60),
    updatedAt: UPDATED_AT,
    manualAllowed: false,
    error: null,
  };
}

export async function checkMarketDiscovery({
  browseStage,
  marketDetails,
  opened,
  view,
  card,
  cards,
  click,
  type,
  waitFor,
  zh,
  check,
}: {
  browseStage: ParentNode;
  marketDetails: Record<string, MarketPluginDetails>;
  opened: string[];
  view: (key: string, title: string, props?: Partial<PluginMarketViewProps>, narrow?: boolean) => Promise<{ stage: HTMLElement; unmount: () => Promise<void> }>;
  card: (stage: ParentNode, name: string) => HTMLElement | null;
  cards: (stage: ParentNode, section: string) => (string | null)[];
  click: (element: Element | null | undefined) => Promise<void>;
  type: (input: HTMLInputElement, value: string) => Promise<void>;
  waitFor: <T>(find: () => T | null | undefined, what: string) => Promise<T>;
  zh: boolean;
  check: (condition: unknown, message: string) => void;
}) {
  check(!browseStage.querySelector("[data-market-section='weekly-new']"), "The weekly-new bar stays hidden when no plugin was first listed in the last 7 days");
  marketDetails["@fuyu/base-desktop-widgets"] = {
    ...RSS_DETAILS,
    name: "@fuyu/base-desktop-widgets",
    displayName: loc("桌面组件", "Desktop widgets"),
    description: loc("把浮屿与插件小组件固定在桌面壁纸上方", "Pin Fuyu and plugin widget cards onto your desktop wallpaper"),
    installedVersion: "1.0.0",
    latestVersion: "1.0.0",
    try: false,
    network: [],
  };
  const snapshot = discoverySnapshot(Date.now());
  const discovery = await view("discovery", zh ? "上新与更新发现" : "Discovering new and updated plugins", { snapshot });
  const { stage } = discovery;
  const expectedStagedText = zh
    ? "已准备好，暂由内置桌面组件运行"
    : "Ready; run by built-in Desktop widgets for now";

  await click(stage.querySelector("[data-market-section='installed'] [data-action='market-toggle-installed']"));
  const stagedOwnedRow = card(stage, "@fuyu/base-desktop-widgets");
  const regularOwnedRow = card(stage, "@fuyu/system-monitor");
  check(
    stagedOwnedRow?.getAttribute("data-market-staged") === "desktop-widgets"
      && Boolean(stagedOwnedRow?.textContent?.includes(expectedStagedText))
      && !regularOwnedRow?.hasAttribute("data-market-staged"),
    "Stage-1 pending builtin migration plugin explains in Market › Installed that it is ready while the built-in runs",
  );
  const openedBeforeOwnedManage = opened.length;
  await click(stagedOwnedRow?.querySelector("[data-action='market-manage']"));
  check(
    opened.slice(openedBeforeOwnedManage).join(",") === "view:appearance",
    "Clicking Manage on a stage-1 migration plugin in Market › Installed jumps to the built-in Desktop widgets settings page",
  );

  const weeklyItems = [...stage.querySelectorAll<HTMLElement>("[data-market-section='weekly-new'] [data-market-weekly-new]")].map((node) => node.dataset.marketWeeklyNew);
  check(
    weeklyItems.join(",") === "@fuyu/base-desktop-widgets,@a/2fa"
      && Boolean(stage.querySelector("[data-market-weekly-new='@fuyu/base-desktop-widgets'] [data-weekly-state='staged']"))
      && !stage.querySelector("[data-market-weekly-new='@fuyu/base-desktop-widgets'] [data-weekly-state='installed']"),
    `Weekly-new strip marks stage-1 auto-installed base-desktop-widgets as staged instead of ordinary installed (${weeklyItems.join(",")})`,
  );
  await click(stage.querySelector("[data-market-weekly-new='@fuyu/base-desktop-widgets']"));
  const detail = await waitFor(() => document.querySelector<HTMLElement>("[data-market-detail-modal='@fuyu/base-desktop-widgets']"), "base-desktop-widgets detail modal");
  check(
    Boolean(detail.querySelector("[data-detail-staged='desktop-widgets']"))
      && Boolean(detail.querySelector(".market-card__staged"))
      && !detail.querySelector(".market-card__installed"),
    "Detail modal explains the stage-1 migration status instead of showing an ordinary Installed badge",
  );
  const openedBeforeDetailManage = opened.length;
  await click(detail.querySelector("[data-action='market-manage']"));
  check(
    opened.slice(openedBeforeDetailManage).join(",") === "view:appearance"
      && !document.querySelector("[data-market-detail-modal='@fuyu/base-desktop-widgets']"),
    "Clicking Manage inside the detail modal jumps to the built-in Desktop widgets settings and closes the modal",
  );

  await click(stage.querySelector(".market-toolbar .select-control__trigger"));
  await click(stage.querySelector(".market-toolbar .select-control__option[data-value='newest']"));
  const newestOrder = cards(stage, "newest").join(",");
  check(
    newestOrder === "@fuyu/base-desktop-widgets,@fuyu/weather,@fuyu/system-monitor,@fuyu/mobile-bridge,@a/2fa,@fuyu/devices",
    `Newest sort orders by latest listing or release time and includes installed and updatable plugins (got ${newestOrder})`,
  );
  check(
    Boolean(card(stage, "@fuyu/base-desktop-widgets")?.querySelector("[data-new='true']"))
      && !card(stage, "@fuyu/base-desktop-widgets")?.querySelector("[data-recent-update]")
      && card(stage, "@fuyu/base-desktop-widgets")?.querySelector("[data-market-migration-note='desktop-widgets']")?.textContent === expectedStagedText
      && Boolean(card(stage, "@fuyu/base-desktop-widgets")?.querySelector(".market-card__staged"))
      && !card(stage, "@fuyu/base-desktop-widgets")?.querySelector(".market-card__installed")
      && Boolean(card(stage, "@fuyu/weather")?.querySelector("[data-recent-update='1.10.0']"))
      && !card(stage, "@fuyu/weather")?.querySelector("[data-new]")
      && Boolean(card(stage, "@fuyu/system-monitor")?.querySelector("[data-recent-update='1.4.0']"))
      && Boolean(card(stage, "@fuyu/system-monitor")?.querySelector(".market-card__installed"))
      && Boolean(card(stage, "@fuyu/weather")?.querySelector("[data-action='market-update']"))
      && !card(stage, "@fuyu/devices")?.querySelector("[data-new], [data-recent-update]"),
    "Newest cards distinguish stage-1 staged migration plugins from ordinary installed and updatable plugins",
  );

  await click(stage.querySelector("[data-market-surface='desktop-widget']"));
  const desktopNewest = cards(stage, "newest").join(",");
  check(
    desktopNewest === "@fuyu/base-desktop-widgets,@fuyu/weather,@a/2fa"
      && !card(stage, "@fuyu/base-desktop-widgets")?.querySelector("[data-action='market-add-to-desktop']"),
    `Desktop widgets surface includes foundation capability plugins like base-desktop-widgets without offering a widget card pin action (got ${desktopNewest})`,
  );
  const searchInput = stage.querySelector<HTMLInputElement>(".market-toolbar input")!;
  await type(searchInput, zh ? "桌面组件" : "Desktop widgets");
  await waitFor(() => cards(stage, "results")[0] === "@fuyu/base-desktop-widgets", "searching Desktop widgets on desktop-widget surface");
  check(cards(stage, "results")[0] === "@fuyu/base-desktop-widgets", "Searching Desktop widgets finds @fuyu/base-desktop-widgets first");
  await click(stage.querySelector(".plugin-search__clear"));
  await click(stage.querySelector("[data-market-surface='island']"));

  const narrow = await view("discovery-narrow", zh ? "上新与更新发现（窄窗口）" : "Discovering new and updated plugins (narrow)", { snapshot }, true);
  await click(narrow.stage.querySelector(".market-toolbar .select-control__trigger"));
  await click(narrow.stage.querySelector(".market-toolbar .select-control__option[data-value='newest']"));
  const narrowWeekly = narrow.stage.querySelector<HTMLElement>("[data-market-section='weekly-new']")!;
  const narrowCards = [...narrow.stage.querySelectorAll<HTMLElement>(".market-card")];
  check(
    narrowWeekly.scrollWidth <= narrowWeekly.clientWidth + 1
      && narrowCards.every((node) => node.scrollWidth <= node.clientWidth + 1),
    "Weekly-new bar and newest cards do not overflow in a 340px narrow window",
  );

  const now = Date.now();
  const ago = (days: number) => new Date(now - days * DAY).toISOString();
  const stagedItem = (name: string, zhName: string, enName: string, phase: string, days: number): MarketCatalogPlugin => ({
    ...snapshot.plugins[5],
    name,
    displayName: loc(zhName, enName),
    pendingBuiltinMigration: { builtinId: "desktop-widgets", phase },
    firstPublishedAt: ago(days),
    install: ver("1.0.0", ago(days), { official: true }),
  });
  const edgeSnap: MarketCatalogSnapshot = {
    plugins: [
      stagedItem("@fuyu/pending-prep", "待准备组件", "Preparing widgets", "stage1-pending", 1),
      stagedItem("@fuyu/rolled-back-target", "已回滚组件", "Rolled-back widgets", "rolled-back", 2),
      stagedItem("@fuyu/invalid-target", "校验失败组件", "Invalid widgets", "stage1-invalid", 2.5),
      stagedItem("@fuyu/already-hosted", "已接管组件", "Hosted widgets", "stage1-verified", 3),
      {
        name: "@nori/warned-update", official: false, publisher: { github: "nori", official: false },
        displayName: loc("白噪音增强", "Focus sounds plus"), description: loc("有风险提示的待更新插件", "Installed plugin with a warned update"),
        categories: ["productivity"], icon: ICON_SVG, firstPublishedAt: ago(30), installedVersion: "1.0.0", enabled: true,
        source: "market", revoked: false, blocked: null, install: null, manual: { ...ver("1.1.0", ago(0.1)), warned: true }, autoUpdate: null,
      },
    ],
    installed: [], marketSince: ago(60), updatedAt: UPDATED_AT, manualAllowed: false, error: null,
  };
  const edge = await view("migration-and-updates", zh ? "迁移状态细分与时间排序保留更新" : "Migration phase copy and time-sorted updates", {
    snapshot: edgeSnap, hostedPluginIds: new Set(["@fuyu/already-hosted"]),
  });
  await click(edge.stage.querySelector(".market-toolbar .select-control__trigger"));
  await click(edge.stage.querySelector(".market-toolbar .select-control__option[data-value='newest']"));
  const expectedPreparing = zh ? "正在准备，暂由内置桌面组件运行" : "Preparing; run by built-in Desktop widgets for now";
  const expectedRolledBack = zh ? "已回滚，暂由内置桌面组件运行" : "Rolled back; run by built-in Desktop widgets for now";
  const expectedInvalid = zh ? "校验失败，暂由内置桌面组件运行" : "Verification failed; run by built-in Desktop widgets for now";
  check(
    Boolean(card(edge.stage, "@nori/warned-update")?.querySelector("[data-action='market-update']")) && !edge.stage.querySelector("[data-market-more-all]"),
    "Time-based sort in Curated keeps installed plugins with warned/unreviewed updates visible instead of dropping them",
  );
  check(
    card(edge.stage, "@fuyu/pending-prep")?.querySelector("[data-market-migration-note='desktop-widgets']")?.textContent === expectedPreparing
      && card(edge.stage, "@fuyu/rolled-back-target")?.querySelector("[data-market-migration-note='desktop-widgets']")?.textContent === expectedRolledBack
      && card(edge.stage, "@fuyu/invalid-target")?.querySelector("[data-market-migration-note='desktop-widgets']")?.textContent === expectedInvalid
      && Boolean(card(edge.stage, "@fuyu/already-hosted")?.querySelector(".market-card__installed"))
      && !card(edge.stage, "@fuyu/already-hosted")?.querySelector("[data-market-migration-note]"),
    "Market cards distinguish preparing, rolled-back, and failed-verification migration phases and ignore stale markers once hosted",
  );
}
