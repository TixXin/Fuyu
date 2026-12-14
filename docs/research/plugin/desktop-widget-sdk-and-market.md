# 桌面组件开发能力开放与独立桌面组件市场方案调研（#1791）

> 状态：**已完成并归档（2026-12-08，用户拍板 5 项决策全部采用推荐的方案 A，实施见归档任务 [E109](../../tasks/0-archive/E/E109.md)）**。
>
> 日期：2026-12-08。问题：针对群反馈 `FB-69` 衍生单 [#1791](https://github.com/TixXin/Fuyu/issues/1791)，调研并设计「面向开发者开放桌面组件开发能力（基于岛插件扩展并复用岛数据）、支持自定义样式/动效/背景（含液态玻璃与单图/文件夹轮播）、明确安全与反向调用边界、并支持独立桌面组件市场分类」的完整方案。范围：核查浮屿仓内最新主干代码（含 #1609 / `C233` 桌面层与多屏画布、PR #1792 / #1783 `system-control/v1` 与 `layer: "desktop"`、#1685 插件市场精选、`packages/plugin-manifest`、`packages/plugin-market`、`plugins/v3/official/*`、`src/desktop/ui/lib/theme/wallpaperSlice.ts`），并对比 Rainmeter、Übersicht、Seelen UI 与 Windows Widgets 等桌面组件生态。相关单据：#1791（任务 [E109](../../tasks/0-archive/E/E109.md)）、#1609（`C233`）、#1783、#1789。

## 结论与核心建议

1. **浮屿的桌面组件地基已完成约 60%，完全不需要另起炉灶**。`C233`（Windows/macOS 双端桌面层与多屏单画布）与 `#1783`（`system-control/v1` 四级分级授权、第三方 `island.widget/v1` 上桌面、`windows/v1` 的 `layer: "desktop"`）均已合入 `main`。
2. **对照 #1791 诉求，当前存在 5 个明确缺口**：
   - **生态形态未区分**：清单（`fuyu`）与市场索引（`index.v3.json`）缺少产物形态标识，前端 `MarketCatalogPlugin` 未透传 `slots`，用户无法在市场中独立浏览「桌面组件」；
   - **官方插件数据未开放**：内置核心服务（待办、日历、计时、Agent、媒体、系统状态）很全，但 **20 个官方插件目前全部没有 `provides` 服务**——群友举例的「时间 + 日期 + 天气」组合卡目前拿不到 `@fuyu/weather` 的已配置天气数据；
   - **外壳与背景能力写死**：桌面卡片目前只有全局单一透明度滑块，不支持单卡独立外观、多实例、无边框自绘、真壁纸液态玻璃，也不支持单图/文件夹定时轮播；
   - **桌面专属插槽与功耗护栏缺失**：`island.widget/v1` 绑定了岛展开页的固定网格尺寸，缺少自由拉伸、`frameless` 轮廓、单卡配置抽屉及桌面遮挡/省电生命周期透传；
   - **反向触发岛行为不统一**：目前仅硬编码拦截内置待办 `.todo-widget__add`，第三方组件缺少受控的「跳岛导航」白名单接口。
3. **推荐架构（同源内核、分层扩展、宿主托底、市场分栏）**：
   - **包与清单**：沿用同一 `.fuyu` 包与签名/审核/更新管线，新增可选字段 `fuyu.kind: "island" | "desktop-widget" | "hybrid"`，实现零破坏兼容与形态区分；
   - **渲染与 SDK**：新增桌面专槽 **`desktop.widget/v1`**（支持多实例、自由拉伸、`card / glass / frameless` 三档外壳、单卡配置与 `visible / reducedMotion / powerMode` 生命周期），同时向下兼容现有 `island.widget/v1`（一套代码双端运行）及 `windows/v1`（`layer: "desktop"`）；
   - **数据与背景**：先开放 `@fuyu/weather` 的 `fuyu.weather/v1` 作为官方插件数据复用样板；将「透明度、真壁纸液态玻璃（复用现有 `get_wallpapers` + `wallpaperSlice.ts`）、单图/文件夹定时轮播（Rust 受控资源代理 + 自动降采样）」做进宿主级卡片背景层，安全且开箱即用；
   - **安全与市场**：安全与系统权限严格归口 #1783 的 L0–L3 与 `fuyu.permissions`；市场顶部升级为「**岛插件 / 桌面组件 / 动作**」一级分栏，并预留与 #1789（审批精选、评级、统计）正交的索引字段。

---

## 一、仓内现状盘点与缺口核查

### 1.1 已就绪底座（2026-12-08 `main` 实况）

| 能力维度 | 当前实现位置 | 已具备能力 |
|---|---|---|
| **Windows / macOS 桌面层** | `src/desktop/tauri/src/win32/desktop_layer.rs`、`src/desktop/tauri/src/macos/desktop_layer.rs`、`src/desktop/tauri/src/desktop_widgets/` | 独立透明无边框窗口置于壁纸之上、普通窗口之下；不抢焦点、不进任务栏/Alt+Tab；多屏每屏独立画布（`desktop-widgets-<n>`）；空白桌面动态点击穿透；遮挡检测与 Windows 30 秒 `webview_suspend` 休眠 |
| **共享画布 + 第三方发现** | `src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp.tsx`、`src/desktop/ui/features/desktop-widgets/plugin/settings.tsx` | 复用 `island.widget/v1`，自动发现已安装的第三方插件小组件并在「设置 → 外观 → 桌面组件」列出开关 |
| **独立桌面层插件窗口** | `src/desktop/tauri/src/plugin_kernel/plugin_windows.rs`（#1783 合入） | `ctx.windows.create({ layer: "desktop" })` 与 `alwaysOnTop` 互斥，复用桌面层且受 `plugin-windows/v1` 护栏管控 |
| **系统级 API 分级授权** | `docs/architecture/plugins/system-control.md`、`src/desktop/tauri/src/plugin_kernel/system_control*.rs`（#1783 合入） | 统一归口 `fuyu.permissions`（`system:read` 与 `system:audio/display/power/apps`），写操作默认关闭、主宿主专调、限速、50 条审计日志与防休眠锁自动释放 |
| **壁纸坐标采样底座** | `get_wallpapers`、`wallpaper-changed`、`src/desktop/ui/lib/theme/wallpaperSlice.ts` | 主岛已具备按显示器与屏幕矩形精准裁切当前系统壁纸并做模糊/饱和度/对比度保护的能力，**可直接复用于桌面组件的真壁纸液态玻璃** |
| **内置岛数据服务** | `packages/plugin-services/`、`docs/plugins/services-and-slots.md` | 已稳定开放 `todos/v1`、`calendar/v1`、`timers/v1`、`agents/v1`、`approvals/v1`、`media/v1`、`lyrics/v1`、`messages/v1`、`clipboard/v1`、`system-context/v1`、`system-control/v1` 等 20+ 服务 |

### 1.2 对照 #1791 诉求的 5 个核心缺口

| #1791 诉求点 | 现状核查结果 | 核心缺口 |
|---|---|---|
| **1. 独立桌面组件市场与类型区分** | `packages/plugin-manifest/src/manifest.mjs` 的 `APP_FIELDS` 无形态字段；`packages/plugin-services/src/services/market.d.mts` 的 `MarketCatalogPlugin` 未透传 `slots`；`PluginMarketView.tsx` 仅把 `actions` 塞进分类芯片 | 市场无法区分「岛插件」与「桌面组件」；纯桌面组件装完后缺少「立即放到桌面」闭环引导 |
| **2. 复用岛内已有数据** | 核查 `plugins/v3/official/*/package.json` 全部 20 个官方插件，**`provides` 字段全为空**；仅有 `weather` 和 `stock` 两个官方插件注册了 `island.widget/v1` | 开发者读不到 `@fuyu/weather`、`@fuyu/world-clock`、`@fuyu/countdown` 等官方插件数据，做「时间+天气」小组件被迫重复拉接口、重复配城市 |
| **3. 自定义内容、多样式、动效与背景** | `DesktopWidgetsApp.tsx` 固定三档尺寸（`s: 208×144`、`m: 320×176`、`l: 320×272`）、单实例去重（按 `id`）、全局统一透明度滑块（40–100%）、固定圆角与内边距、无背景图/轮播、CSS `backdrop-filter` 在透明 WebView 无法穿透模糊桌面壁纸 | 无法一组件多实例；无法无框透明或真壁纸液态玻璃；无单卡外观/配置抽屉；无安全的本地单图/文件夹定时轮询背景管线 |
| **4. 动效与功耗边界** | 画布仅给内置组件设 `setPanelAwake(visible)`，未透传给第三方小组件 props，也无遮挡自动暂停卡片 CSS 动画的统一声明 | 第三方自定义动效容易在后台或全屏遮挡时持续空转耗电 |
| **5. 反向触发岛行为与权限边界** | `DesktopWidgetsApp.tsx` 硬编码拦截 `.todo-widget__add` 跳待办页；`ctx.island.open(page?)` 严格限制 `not-owner`（只能开自己的岛页面） | 纯桌面组件展示待办/日历/天气/Agent 时，无法通过标准受控接口一键跳到对应岛页面 |

---

## 二、外部桌面组件生态对比与借鉴

调研 Windows / macOS 主流桌面组件与扩展平台（2026-12 检索核对），提炼对浮屿最有价值的架构经验：

| 平台 / 项目 | 技术栈与渲染 | 形态与市场组织 | 背景 / 液态玻璃与资源 | 对浮屿的启示 |
|---|---|---|---|---|
| **Rainmeter**（Windows） | 原生 GDI/D2D，`.ini` 区分 `Measures`（数据源）与 `Meters`（视觉表现） | 无官方内置市场，社区松散分发皮肤包 | 原生窗口模糊 + 皮肤完全自绘透明/图片 | **数据源与视觉解耦**理念极佳：浮屿的「服务（Measures）+ 桌面组件（Meters）」架构天然对应这一分工，但需用官方签名市场解决分发与安全 |
| **Übersicht**（macOS） | 桌面层 WebView，HTML/CSS/JS + Shell 命令 | 独立社区小组件画廊（按用途分类） | 纯 CSS 控制透明度、模糊与动效 | Web 技术写桌面组件的创作门槛极低、样式表现力最强；但直接放开 Shell 命令存在安全与功耗隐患，浮屿应保持服务化封装 |
| **Seelen UI**（Windows 10/11） | Tauri / WebView2 桌面壳，TS/Svelte SDK + `metadata.yml` 清单 | **统一资源底座 + 市场按类型分栏**（主题 / 小组件 / 插件 / 壁纸） | 暴露统一 CSS 设计令牌与模糊/主题色变量 | 证明「**同一套包与签名基础设施，按清单类型在市场中分栏呈现**」远优于维护多套割裂市场 |
| **Windows 11 Widgets（Adaptive Cards）** | JSON 声明式卡片模板，宿主统一渲染 | 依附系统 Widgets Board，强宿主统一视觉 | 宿主统管材质，开发者不能自定义动效/排版 | 过度声明式会扼杀群友最在意的「自定义时间样式、内容搭配与动效」创意；浮屿应走 **React 组件自由度 + 宿主统一外壳/背景可选托底** 的折中路线 |

---

## 三、总体架构设计（四大支柱）

```mermaid
flowchart TB
    subgraph Market["插件与桌面组件市场（统一签名索引 index.v3.json）"]
        M1["岛插件（kind: island）"]
        M2["桌面组件（kind: desktop-widget / hybrid）"]
        M3["动作（actions）"]
    end

    subgraph Manifest["同一 .fuyu 包格式与审核管线（@fuyu/plugin-manifest & review）"]
        P1["fuyu.kind / desktopWidgets 元数据"]
        P2["fuyu.inject（消费岛数据服务）"]
        P3["fuyu.permissions（对齐 #1783 L0-L3）"]
    end

    subgraph Data["岛内数据层（数据源与视图解耦）"]
        D1["内置核心服务：todos / calendar / timers / agents / media / system-*"]
        D2["官方插件数据服务：fuyu.weather/v1（首期）· countdown · world-clock ..."]
    end

    subgraph Runtime["桌面承载层（Win / Mac 多屏单画布 + 独立桌面窗）"]
        R1["宿主级卡片外壳与背景层（经典 / 真壁纸液态玻璃 / 单图与文件夹轮播）"]
        R2["desktop.widget/v1（专槽：多实例 / 自由拉伸 / 无框 / 单卡配置）"]
        R3["island.widget/v1（兼容双端通用组件）"]
        R4["windows/v1 layer: desktop（异形/隔离独立窗）"]
    end

    subgraph Safety["安全与功耗护栏"]
        S1["Rust 受控背景图代理（选图授权 / 降采样 / 无裸 fs）"]
        S2["受控跳岛白名单 ctx.island.openBuiltin（手势+限频）"]
        S3["遮挡暂停（visible=false）+ 30s WebView 休眠 + 减少动态效果"]
    end

    Market --> Manifest
    Manifest --> Runtime
    Data --> Runtime
    Safety --> Runtime
```

---

### 支柱一：生态定位与清单模型 —— 同源包格式 + 显式形态区分

**核心原则**：不造第二套 `.fuyu-widget` 包格式、不造第二套插件宿主。所有签名校验、审核 CI、冷静期、撤销名单、自动更新、`requires` 依赖安装全部 100% 复用。

#### 1. 清单（`package.json` → `fuyu`）增量扩展

在 `@fuyu/plugin-manifest` 新增两个**可选字段**（对旧版浮屿零破坏，旧版忽略未知字段）：

```json
{
  "name": "@someone/zen-clock-widget",
  "version": "1.0.0",
  "fuyu": {
    "manifest": 1,
    "kind": "desktop-widget",
    "displayName": { "zh-CN": "禅意时钟天气", "en": "Zen Clock & Weather" },
    "description": { "zh-CN": "支持多套表盘、动态背景与岛内天气同步的桌面时钟。", "en": "Customizable desktop clock with weather sync and dynamic backgrounds." },
    "categories": ["information"],
    "icon": "assets/icon.svg",
    "client": { "island": "dist/widget.js" },
    "slots": ["desktop.widget/v1"],
    "inject": {
      "optional": ["fuyu.weather/v1", "todos/v1"]
    },
    "desktopWidgets": {
      "defaultSize": "m",
      "resizable": true,
      "supportsFrameless": true
    }
  }
}
```

| 字段 | 取值与默认 | 用途 |
|---|---|---|
| `fuyu.kind` | `"island"`（默认）\| `"desktop-widget"` \| `"hybrid"` | 显式声明产物主形态：`desktop-widget` 表示纯桌面组件（不向岛页头/收起条添加入口，安装后默认引导「添加到桌面」）；`hybrid` 表示同时提供岛功能与桌面组件（例如 `@fuyu/weather`、待办增强等），两类市场入口均可见并带清晰角标 |
| `fuyu.desktopWidgets` | 可选摘要对象（`defaultSize`, `resizable`, `supportsFrameless`） | 进 `index.v3.json` 供桌面组件市场展示支持尺寸、是否可自由拉伸、是否支持透明无框 |

> **兼容推导规则**：老插件未写 `kind` 时，默认按 `"island"` 处理；若其 `slots` 中包含 `island.widget/v1` 或 `desktop.widget/v1`（如现有 `@fuyu/weather`、`@fuyu/stock`），在市场中自动具备「可放桌面」标签并可出现在桌面组件市场的「岛插件附带」分组中，无需强制修改存量插件。

---

### 支柱二：桌面组件 SDK 扩展 —— `desktop.widget/v1` 专槽 + 兼容 `island.widget/v1`

#### 路线选型对比

| 方案 | 做法 | 优点 | 缺点 |
|---|---|---|---|
| **方案 A（推荐）** | **新增 `desktop.widget/v1` 专槽**，同时继续兼容 `island.widget/v1` 与 `windows/v1 (layer: "desktop")` | 1. 不污染岛首页 4 列 120px 网格约束；<br>2. 桌面专槽可放开多实例、自由拉伸、无框自绘、单卡配置抽屉；<br>3. 已有 `island.widget/v1` 零改动继续双端运行 | 需要维护一个新插槽定义与对应文档 |
| **方案 B** | 仅给 `island.widget/v1` 加可选属性 | 插槽数量不增加 | 桌面专属大尺寸/相框组件会混进岛首页「添加组件」列表；岛网格不支持自由无框与单卡背景，字段耦合混乱 |

#### `desktop.widget/v1` 契约设计

```ts
export type DesktopWidgetChrome = "card" | "glass" | "frameless";

export interface DesktopWidgetMeta {
  label: SlotTitle;
  description?: SlotTitle;
  icon?: SlotIcon;
  sizes?: readonly ("s" | "m" | "l" | "w" | "xl")[];
  defaultSize?: "s" | "m" | "l" | "w" | "xl";
  resizable?: {
    minWidth: number;   // 如 144
    minHeight: number;  // 如 96
    maxWidth?: number;  // 如 960
    maxHeight?: number; // 如 640
    step?: number;      // 默认 16px 网格
  };
  defaultChrome?: DesktopWidgetChrome;      // 默认 "card"
  allowCustomBackdrop?: boolean;            // 默认 true：允许用户套宿主液态玻璃/背景图/轮播
  multipleInstances?: boolean;              // 默认 true：允许桌面同时放多个实例
  configSchema?: PluginConfigSchema;        // 单卡片实例级配置（如时钟样式、时区、展示项组合）
}

export interface DesktopWidgetProps {
  instanceId: string;                       // 单实例唯一 ID（支持同组件放多张卡）
  width: number;                            // 当前可用内容像素宽
  height: number;                           // 当前可用内容像素高
  size?: "s" | "m" | "l" | "w" | "xl";
  surface: "desktop";
  visible: boolean;                         // 桌面是否未被全屏/最大化窗口遮挡
  reducedMotion: boolean;                   // 系统减少动画或浮屿关闭动效
  powerMode: "normal" | "saver";            // 省电模式信号
  chrome: DesktopWidgetChrome;              // 当前卡片实际生效的外壳形态
  config: Record<string, unknown>;          // 当前实例的配置值
  updateConfig(patch: Record<string, unknown>): void;
}
```

- **同步小增强 `island.widget/v1`**：在 `DesktopWidgetsApp.tsx` 渲染 `island.widget/v1` 时，增量注入只读可选字段 `surface?: "island" | "desktop"`、`visible?: boolean`、`reducedMotion?: boolean`，让双端通用组件也能感知自己正在桌面上运行。
- **数据模型升级（`fuyu-desktop-widgets`）**：
  - 将 `DesktopWidgetItem` 从以 `id` 唯一升级为 `{ instanceId, widgetId, x, y, width?, height?, size, monitorKey?, appearance?, config? }`（旧数据无 `instanceId` 时平滑迁移为 `instanceId = id, widgetId = id`，100% 兼容 `contracts.md`）。
  - 卡片悬浮工具栏增加「**外观与配置**」齿轮图标，点击后在设置窗或轻量浮层中打开该卡片实例的 **内容配置（来自 `configSchema`）+ 外观背景（透明度/材质/背景图与轮播）**。

---

### 支柱三：岛数据复用、自定义背景/液态玻璃管线与动效护栏

#### 3.1 打通「岛数据复用」最后一公里

群友原话指出核心价值在于「*很多数据是来自于现在岛数据的*」（时间、日期、天气、待办、Agent 状态等）。当前核查与补齐计划：

| 数据域 | 当前服务 | 状态 | 建议动作 |
|---|---|---|---|
| 待办、日程、计时器 | `todos/v1`、`calendar/v1`、`timers/v1` | 已开放（含 `changed` 事件） | 直接复用，补桌面组件示例 |
| AI Agent 状态 / 审批 | `agents/v1`、`approvals/v1` | 已开放（含实时事件与分级权限） | 直接复用 |
| 音乐播放与歌词 | `media/v1`、`lyrics/v1` | 已开放 | 直接复用 |
| 系统监控与控制 | `system-context/v1`、`system-control/v1` | 已开放（L1/L2 分级授权） | 直接复用 |
| **天气预报与实况** | **无**（`@fuyu/weather` 未提供服务） | **核心缺口** | **首期优先为 `@fuyu/weather` 新增 `fuyu.weather/v1`**（`current()`、`forecast()`、`location()`、`changed` 事件），第三方组件 `inject.optional: ["fuyu.weather/v1"]` 即可零配置读取岛内天气 |
| **世界时钟 / 倒数日 / 番茄钟 / 股票** | **无**（对应官方插件均未 `provides`） | 后续缺口 | 第 2–3 期按需为官方插件补齐只读 `fuyu.<name>/v1` 数据契约 |

> **为什么推荐「可选注入 + 优雅降级」？** 第三方时间天气小组件声明 `inject.optional: ["fuyu.weather/v1"]` 时：用户若已装 `@fuyu/weather`，直接共享数据；若未装，组件展示时间与日期并在配置页提示「安装官方天气插件以显示天气」，一键跳转市场，不强绑、不报错。

#### 3.2 宿主级「卡片外观、真壁纸液态玻璃与背景图/文件夹轮播」管线

群友提出的表现层诉求非常典型且普适（几乎所有时钟、待办、相框、歌词桌面组件都会用到）：
> *透明度、液态玻璃、背景图选择 / 填充 / 适配 / 指定单文件或文件夹自轮询效果*

**关键设计决策：将通用背景与材质层做成宿主托管能力（`DesktopWidgetAppearance`），而不是要求每个插件用 Node `fs` 各自重写。**

1. **四档卡片材质（`appearance.material`）**：
   - `solid`：经典纯色/主题底色 + `opacity`（`0–100%`，下限从当前 40% 放开到 0%，支持完全无底浮字）；
   - `liquid-glass`：**真壁纸透出液态玻璃**。桌面画布位于壁纸正上方，**直接复用浮屿现有的 `get_wallpapers` + `src/desktop/ui/lib/theme/wallpaperSlice.ts`**，按每张卡片在对应显示器的精确坐标裁切出背后壁纸图块，在卡片底层渲染 `blur + saturate + 镜面高光 + 油膜边 + 文字对比度保护`。相比 DXGI 抓屏，**CPU/GPU 开销接近静态图，且不存在 OBS 采集隐藏与 Win11 24H2 DWM 兼容问题**；
   - `image`：**自定义背景图 / 文件夹轮播**：
     - 来源模式：`file`（单文件）或 `folder`（文件夹轮询）；
     - 适配方式：`cover`（填充裁切）、`contain`（完整适配）、`fill`（拉伸）；
     - 轮询策略：间隔（30s / 1m / 5m / 15m / 30m / 1h）、顺序/随机、淡入切换时长（尊重 `reducedMotion`）；
     - 可读性保护：独立调节背景暗度遮罩（`scrim`: 0–80%）与背景轻模糊（`blur`: 0–24px），确保前景时间/文字清晰。
   - `frameless`（透明无框）：隐藏默认边框、阴影与固定内边距，让插件完全掌控异形轮廓（如圆形模拟表盘、纯大号排版时钟）。

2. **本地图片/文件夹的安全与内存管线（严防安全与 OOM 隐患）**：
   - **绝不放开插件前端 `file://` 或鼓励第三方小组件用 `fs` 扫描任意磁盘路径**；
   - 用户在卡片外观设置中点击「选择图片 / 选择文件夹」时，由 **Rust 侧原生文件对话框** 拿到用户显式授权的路径，存入宿主私有配置（`<fuyuHome>/desktop-widget-media.json`，插件不可篡改）；
   - Rust 侧为该卡片实例签发受控 URL（走既有 `fuyu-plugin://localhost/desktop-media/<grantId>/<assetHash>`）：
     - 严格校验扩展名白名单（`.png/.jpg/.jpeg/.webp/.avif/.gif`）、过滤符号链接、不递归深层目录（上限 500 张，单文件上限 20 MB）；
     - **自动按卡片物理像素 2× 上限降采样并做磁盘小图缓存**（避免用户选了一个 4K/8K 摄影文件夹导致 WebView 瞬间暴涨 300 MB 内存）；
     - 桌面被遮挡（`visible === false`）或休眠时自动暂停文件夹轮播计时，零后台磁盘 IO。

3. **开发者自定义样式与动效规范**：
   - 组件内部完全保留 React + CSS（含 `@keyframes`、SVG、Canvas）创作自由，可设计多种时间表盘预设、数字翻页、指针扫秒、天气微动效；
   - 宿主提供三层功耗护栏：
     1. 遮挡时画布根节点加 `data-desktop-paused="true"`，CSS 全局暂停非必要动画（`animation-play-state: paused`），同时向组件传 `visible: false` 停掉 JS 计时器；
     2. 持续遮挡 30 秒后复用 Windows `webview_suspend` 挂起进程；
     3. `@fuyu/plugin-review` 审核规则增加桌面组件静态提醒（如提醒处理 `visible` / `reducedMotion`，对无条件常驻 `requestAnimationFrame` 标黄人工复核）。

---

### 支柱四：安全边界、反向触发岛行为与「桌面组件市场」

#### 4.1 权限与反向调用边界（与 #1783 严格衔接）

| 能力类别 | 权限模型与调用规则 | 与 #1783 衔接方式 |
|---|---|---|
| **读岛内业务数据**（待办、日历、天气、媒体、Agent 状态） | **L0**：在 `fuyu.inject` 声明，安装确认窗明示「会读取哪些岛数据」 | 同既有第 3 版体系，不新增冗余授权弹窗 |
| **读硬件/系统状态**（CPU/内存/网速/音量/亮度/电池） | **L1**：`fuyu.permissions: ["system:read"]`，安装明示 | 直接复用 #1783 已实现能力 |
| **控制系统硬件**（音量/亮度/防休眠/启停应用）与 **Agent 审批裁决** | **L2**：按域声明写权限，**安装默认关闭**，须在插件详情显式授权；写操作仅限主宿主，桌面画布经 `ctx.host.call` 委托 | 直接复用 #1783 与 `approvals/v1` 已实现能力，含限速与 50 条审计 |
| **桌面组件本地背景图 / 文件夹轮播** | **宿主代管授权**：仅通过用户手势触发系统选图/选目录，Rust 作用域隔离 | 不暴露裸 `fs` 权限，避免为换背景而触发高风险审核 |
| **反向触发主岛行为** | **受控白名单 + 用户手势**：<br>1. 新增 `ctx.island.openBuiltin(page)`，白名单限 `"todo" \| "calendar" \| "timer" \| "agent" \| "music" \| "search"`，须由用户点击手势触发且限频（如 1 次/秒），禁止后台定时弹窗抢焦点；<br>2. 保留 `ctx.island.open(ownPage)` 打开本插件岛页；<br>3. 业务写操作（勾选待办、切歌、启停计时）走对应服务的既有所有权与校验；<br>4. 执行用户工作流动作（`actions/v1.run`）仍受既有风险确认门禁管辖 | 替代 `DesktopWidgetsApp.tsx` 当前对 `.todo-widget__add` 的硬编码，做到内置与第三方一视同仁 |
| **键盘焦点边界** | 桌面画布保持**不抢占键盘焦点**；需要文本输入（如新建待办、搜索）时调 `ctx.island.openBuiltin` 或打开卡片配置弹窗 | 与 `docs/architecture/history/desktop-widgets-plan.md` 既有安全拍板一致 |

#### 4.2 独立「桌面组件市场」设计与 #1789 协同

##### 1. 市场入口与分类结构

目前市场页（`src/desktop/ui/windows/settings/PluginMarketView.tsx`）把「动作」混在分类芯片里。引入桌面组件后，建议在市场页顶部升级为**清晰的一级形态切换（Segmented Tabs）**：

- **岛插件**（默认或记住上次位置）：展示 `kind === "island"` 与 `"hybrid"` 的插件，保留现有「精选 / 全部」和业务分类芯片；
- **桌面组件**：展示 `kind === "desktop-widget"` 以及所有提供 `desktop.widget/v1` / `island.widget/v1` 的 `"hybrid"` 插件：
  - 卡片顶部显示角标区分：**「桌面组件」**（纯桌面）vs **「岛+桌面」**（两栖插件）；
  - 二级筛选标签按桌面场景组织：**全部 / 时钟日历 / 天气资讯 / 待办效率 / 系统监控 / 媒体美化**（复用或映射现有 `categories` + `keywords`）；
  - 卡片底部显式展示「支持尺寸（S / M / L / 自由拉伸）」与「复用数据（如：天气 · 待办）」；
  - **安装后一键闭环**：装完纯桌面组件后，主按钮直接变为 **「添加到桌面」**（若总开关未开则提示并一键开启桌面组件层）；同时在「设置 → 外观 → 桌面组件」顶部加 **「去桌面组件市场获取更多 →」** 快捷入口。
- **动作**：从原分类芯片独立为同级的一级形态，结构更清爽。

##### 2. 索引格式演进与 #1789 协同预留

在 `TixXin/fuyu-plugins` 的 `index.v3.json` 中保持**只增不改、向后兼容**：

```json
{
  "name": "@someone/zen-clock-widget",
  "curation": {
    "tier": "staff-pick",
    "featured": true,
    "reviewedBy": "TixXin"
  },
  "versions": [
    {
      "version": "1.0.0",
      "manifest": {
        "kind": "desktop-widget",
        "slots": ["desktop.widget/v1"],
        "desktopWidgets": {
          "defaultSize": "m",
          "resizable": true,
          "supportsFrameless": true
        },
        "inject": { "optional": ["fuyu.weather/v1"] }
      }
    }
  ]
}
```

- **与 #1789（维护者审批/推荐入驻、安装统计、推荐评级）正交解耦**：
  - 本单（#1791）负责 `manifest.kind`、`manifest.slots`、`manifest.desktopWidgets` 与市场「桌面组件」一级分栏；
  - #1789 负责 `curation`（官方精选/推荐评级，由维护者审核 PR 时写入，随 `index.v3.json` 签名）及匿名安装统计（建议采用与核心签名索引解耦的只读统计端点或低频聚合快照，避免下载计数波动触发高频索引重签）。
- **市场「先试再装（`try`）」自然扩展**：桌面组件若提供 `shots/sample.ts`，`plugin-try-<n>` 试用窗口增加「桌面壁纸预览模式」（内置默认壁纸底图 + 浅/深切换 + 尺寸切换），用户安装前即可所见即所得地看动效和液态玻璃效果。

---

## 四、分阶段实施路线图

建议拆为 3 期推进，每期都可独立验收并合入，不阻塞当前 `C233` 真机验收：

| 阶段 | 核心交付 | 依赖与风险 |
|---|---|---|
| **第 1 期：生态打通与卡片外观升级（MVP）** | 1. `@fuyu/plugin-manifest` 与 `@fuyu/plugin-market` 新增可选 `fuyu.kind`、`desktopWidgets`，`marketStore` 透传 `kind`/`slots`；<br>2. 设置页市场升级为「岛插件 / 桌面组件 / 动作」一级分栏 + 装完一键「放到桌面」+ 设置页导流入口；<br>3. 官方 `@fuyu/weather` 开放只读服务 `fuyu.weather/v1`；<br>4. 桌面画布支持多实例、单卡外观设置（透明度 0–100%、真壁纸液态玻璃复用 `wallpaperSlice.ts`、单图与本地文件夹定时轮播 + Rust 受控降采样代理） | 需确认 `fuyu-plugins` 索引 CI 同步透传新可选字段（老客户端兼容） |
| **第 2 期：专属桌面组件 SDK 与开发者工具** | 1. 新增并转正 `desktop.widget/v1` 插槽（自由拉伸、无框 `frameless`、单卡 `configSchema` 抽屉、透传 `visible/reducedMotion/powerMode`）；<br>2. 扩展受控跳岛接口 `ctx.island.openBuiltin(target)`（用户手势 + 限频），移除 `.todo-widget__add` 硬编码；<br>3. `create-fuyu-plugin` 新增 `desktop-widget` 模板（自带「多样式时钟 + 复用天气」参考实现）；<br>4. `fuyu-plugin preview` 支持模拟桌面壁纸背景与遮挡暂停调试；更新 `docs/plugins/` 开发文档 | 需同步发布新版 `fuyu-plugin` / `create-fuyu-plugin` npm 包 |
| **第 3 期：生态治理与更多数据源联动** | 1. 与 #1789 联动接入 `curation` 精选评级与匿名安装统计；<br>2. 为 `@fuyu/world-clock`、`@fuyu/countdown`、`@fuyu/pomodoro`、`@fuyu/stock` 等补齐只读数据服务；<br>3. 扩展桌面组件精选套装（`bundles`）与试用窗口桌面壁纸预览模式 | 依赖 #1789 拍板与市场仓库治理规则更新 |

---

## 五、拍板记录（2026-12-08，用户定）

用户确认以下 5 项设计选型**全部采用推荐的方案 A**，作为实施基线：

| # | 决策点 | 选定方案（方案 A） | 备选方案（未采用） |
|---|---|---|---|
| **1** | **桌面组件的包体与生态关系** | **沿用同一 `.fuyu` 包格式 + 清单 `fuyu.kind` 区分**（`island` / `desktop-widget` / `hybrid`），复用全部签名、审核、依赖与更新管线 | 另建独立包格式（如 `.fuyu-widget`）与独立市场仓库 |
| **2** | **桌面组件插槽路线** | **新增 `desktop.widget/v1` 专槽**（支持多实例、自由拉伸、`frameless`、单卡配置），同时向下兼容现有 `island.widget/v1` 与 `windows/v1 (layer: "desktop")` | 不加新槽，所有桌面定制属性全部塞进 `island.widget/v1` |
| **3** | **背景图 / 文件夹轮播与液态玻璃实现** | **宿主统一托管卡片背景层**（真壁纸液态玻璃复用 `wallpaperSlice`；单图/文件夹轮播走 Rust 原生选择 + 作用域受控代理 + 自动降采样），插件无需 `fs` 权限 | 放开第三方桌面组件用 Node `fs` 自行扫描读取用户目录图片 |
| **4** | **「桌面组件市场」在客户端的入口位置** | **在现有市场页顶部升级为一级形态分栏**（岛插件 / 桌面组件 / 动作），并在「外观 → 桌面组件」提供直达入口 | 在设置左侧导航栏另建独立的「桌面组件市场」一级页面 |
| **5** | **官方插件数据服务开放节奏** | **第 1 期先开放 `@fuyu/weather` 的 `fuyu.weather/v1` 作为标准样板**，验证跨插件复用闭环后再按需推广到其他官方插件 | 一次性为全部官方插件统一补齐只读数据服务后再发布 |

---

## 来源与参考

- 仓内架构与实现（2026-12-08 核查）：
  - 桌面组件方案与实现：[desktop-widgets-plan.md](/docs/architecture/history/desktop-widgets-plan.md)、`src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp.tsx`、`src/desktop/ui/features/desktop-widgets/`
  - 系统级 API 分级授权：[system-control.md](/docs/architecture/plugins/system-control.md)（PR #1792 / #1783）
  - 插件清单、服务与市场：[v3-package.md](/docs/architecture/plugins/v3-package.md)、[v3-market.md](/docs/architecture/plugins/v3-market.md)、[services-and-slots.md](/docs/plugins/services-and-slots.md)、[plugin-market-curation.md](/docs/research/plugin/plugin-market-curation.md)（#1685）
  - 壁纸采样与液态玻璃：[liquid-glass.md](/docs/research/features/liquid-glass.md)、`src/desktop/ui/lib/theme/wallpaperSlice.ts`
- 外部生态参考（2026-12-08 检索）：
  - Seelen UI 生态与统一资源市场：https://seelen.io/
  - Rainmeter Measures / Meters 架构：https://www.rainmeter.net/
  - Übersicht macOS Web 桌面组件平台：https://tracesof.net/uebersicht/
  - Microsoft Windows Widgets / Adaptive Cards：https://learn.microsoft.com/en-us/windows/apps/design/widgets/
