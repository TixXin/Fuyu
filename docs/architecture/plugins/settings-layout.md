# 设置窗口布局插件插槽 `settings.layout/v1`（方案）

> 状态：**已实现（实验态）**（2026-12-09）。对应任务 [E115](/docs/tasks/0-archive/E/E115.md) · issue #1859。用户已确认第 8 节全部 4 项设计按推荐方案落地。

## 一、目标与非目标

### 目标

- 允许第三方插件与内置布局（`classic` 经典侧栏、`island` 以岛为中心）通过同一套 `settings.layout/v1` 插槽提供设置窗口的布局外壳（导航结构、顶栏/侧栏、首页总览、页面容器编排）。
- 插件只负责“如何组织导航与页面容器”，直接复用浮屿现有的 50+ 个内置设置页与第三方 `settings.section/v1` 分节，无需重写任何业务表单。
- 守住四条体验与安全底线：**冷启动不闪烁、渲染崩溃自动回退、绝不“自锁”变砖、不越权接触设置页敏感控件**。

### 非目标

- 不允许布局插件篡改或替换单个内置设置页的内部表单结构（表单仍归 `settings.category/v1` 与 `settings.section/v1` 管）。
- 不直接把完整的内部 `IslandSettings` 私有类型暴露给外部插件，避免宿主每次增删设置字段都造成外部布局兼容破裂。
- 不改变既有 `settings.category/v1`、`settings.section/v1`、`settings.runner/v1` 的契约。

## 二、现状梳理与架构差距

第 3 版插件的客户端代码由 [loader.mjs](/packages/plugin-base/src/client/loader.mjs) 动态加载进设置窗口的**同一个 React 运行时**，共享 `react`、`react/jsx-runtime`、`fuyu-plugin/ui` 与 `--fuyu-plugin-*` 主题变量。底层运行环境已打通，但当前在设置窗口外壳层存在 **6 处硬编码断点**：

| 层级 | 当前写死的地方 | 带来的限制 |
|---|---|---|
| **1. 布局渲染分支** | [SettingsWindow.tsx](/src/desktop/ui/windows/settings/SettingsWindow.tsx) | 直接做 `layout === "island" ? <IslandFirstLayout> : <LayoutEditor>` 二选一，没有布局插槽分发 |
| **2. 布局清单与存储** | [storage.ts](/src/desktop/ui/windows/settings/island-first/storage.ts)、[LayoutSwitch.tsx](/src/desktop/ui/windows/settings/island-first/LayoutSwitch.tsx) | `SETTINGS_LAYOUTS` 写死为 `["classic", "island"]`，未知值一律回退 `"classic"`；右上角「布局」菜单无法发现插件注册的布局 |
| **3. Rust 窗口尺寸记忆** | [sizing.rs](/src/desktop/tauri/src/settings_window/sizing.rs)、[bounds.rs](/src/desktop/tauri/src/settings_window/bounds.rs) | `SettingsLayout` 为闭枚举 `{ Island, Classic }`，`LayoutSizes` 只有两个固定字段；外部布局既不能声明默认窗口尺寸，也无法按布局独立记忆用户拖过的窗口大小 |
| **4. 布局所需上下文未开放** | [LayoutEditor.tsx](/src/desktop/ui/windows/settings/LayoutEditor.tsx)、[IslandFirstLayout.tsx](/src/desktop/ui/windows/settings/island-first/IslandFirstLayout.tsx) | 分类清单/多语言标题/图标、当前页 `{children}`、拼音与同义词搜索、版本 `whatsNew` 未读角标、功能总开关、页头操作区 `titleAction`、Windows 窗口控制按钮与换页动效全是 `windows/settings/` 内部私有 |
| **5. 冷启动加载时序** | [SettingsWindow.tsx](/src/desktop/ui/windows/settings/SettingsWindow.tsx)、[PluginShortcutOwners.tsx](/src/desktop/ui/windows/settings/PluginShortcutOwners.tsx) | 设置窗口挂载后立刻 `showSettingsWindow()`；外部插件须连上 Node 宿主后异步 `import()`，晚于首帧且目前仅由快捷键页 runner 间接拉起，直接展示会产生先闪经典侧栏再跳变的问题 |
| **6. 故障兜底与防自锁** | — | 布局插件包裹整个设置窗口，若渲染报错、漏渲染「布局」切换菜单或遮挡「插件」页，用户将无法进入插件页停用它 |

```mermaid
flowchart LR
  subgraph Current["现状（写死两套外壳）"]
    SW1["SettingsWindow"] -->|"if island"| I1["IslandFirstLayout"]
    SW1 -->|"else"| C1["LayoutEditor (classic)"]
    R1["Rust SettingsLayout enum\nIsland | Classic"] -.-> SW1
  end

  subgraph Target["目标（settings.layout/v1 统一插槽）"]
    SW2["SettingsWindow\n主动拉起 pluginRuntime('settings')"] -->|"ErrorBoundary + 逃生护栏"| SLOT["settings.layout/v1 插槽"]
    SLOT --> B1["内置: classic (默认)"]
    SLOT --> B2["内置: island"]
    SLOT --> EXT["第三方插件布局 (experimental)"]
    R2["Rust SettingsLayoutId(String)\n+ BTreeMap<String, Size>"] -.-> SW2
  end
```

## 三、插槽定义与 Props 契约

### 1. 协议与清单注册

遵循 [roadmap.md](/docs/architecture/plugins/roadmap.md) 的惯例，先作为**实验接口**落地，经至少 1 个真实插件在 Windows 与 macOS 双端验证后再转正：

- `packages/plugin-base/src/protocol.mjs` 的 `SLOTS` 新增：
  ```js
  "settings.layout/v1": {
    kind: "list",
    perPlugin: 2,
    meta: ["title", "description", "defaultSize", "initialCategory"],
  }
  ```
- `packages/plugin-base/src/app/interfaces.mjs` 的 `APP_INTERFACES` 新增：
  ```js
  "settings.layout/v1": entry("slot", "0.3.18-beta.1", { experimentalAs: "settings-layout/v1" })
  ```
- **ID 命名与去重**：内置布局使用保留 ID `"classic"` 和 `"island"`（禁止外部插件 `replaces` 内置 `"classic"`，保证永远存在可靠的回退兜底）；第三方插件的布局 ID 由加载器或注册校验规范为 `<pluginId>:<localId>`，天然避免多插件撞名。

### 2. 元数据字段

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `id` | `string` | 是 | 布局标识（外部插件自动带插件命名空间前缀） |
| `title` | `LocalizedText` | 是 | 显示在「布局」菜单中的名称（2026-12-12 起菜单在「通用 › 设置窗口的排法」那一行） |
| `description` | `LocalizedText` | 是 | 菜单中的一句简介 |
| `defaultSize` | `{ width: number; height: number }` | 否 | 未记住用户窗口尺寸时的默认尺寸（Rust 侧钳制在 `[680×420, 屏幕工作区 - 边距]` 内；缺省 `980×720`） |
| `initialCategory` | `string` | 否 | 新开设置窗口时默认落点的分类 ID（须存在于可用分类中，否则回退 `"overview"`） |
| `order` | `number` | 否 | 在「布局」菜单中的排序权重（内置默认项始终排第一） |

### 3. 传给布局组件的 `SettingsLayoutProps` 契约

宿主将导航数据、搜索能力、托管控件与当前页内容打包为稳定、只读的 Props 传入，插件不需要也不应直接 import 浮屿内部模块：

```ts
export interface SettingsLayoutCategory {
  readonly id: string;
  readonly label: string;
  readonly entryLabel?: string;
  readonly group: "basics" | "features" | "agents" | "extensions" | null;
  readonly parent?: string;
  readonly tabs?: readonly string[];
  readonly feature?: string;
  readonly icon: ComponentType<{ size?: number; strokeWidth?: number; className?: string }>;
  readonly available: boolean;
  readonly hidden: boolean;
  readonly pageWidth: "standard" | "wide";
  readonly unread: boolean;
}

export interface SettingsLayoutSearchHit {
  readonly page: string;
  readonly pageLabel: string;
  readonly title: string;
  readonly group?: string;
  readonly hint?: string;
}

export interface SettingsLayoutFeatureSwitch {
  readonly id: string;
  readonly label: string;
  readonly enabled: boolean;
  readonly available: boolean;
  toggle(next?: boolean): void;
}

export interface SettingsLayoutProps {
  readonly children: ReactNode;
  readonly activeCategory: string;
  readonly categories: readonly SettingsLayoutCategory[];
  readonly pageTitle: string;
  readonly pageWidth: "standard" | "wide";
  readonly onSelectCategory: (categoryId: string) => void;
  readonly onFocusRow: (categoryId: string, rowTitle: string) => void;
  readonly search: (query: string) => readonly SettingsLayoutSearchHit[];
  readonly titleAction: ReactNode;
  readonly layoutSwitch: ReactNode;
  readonly windowControls: ReactNode;
  readonly devBar: ReactNode;
  readonly featureSwitches: readonly SettingsLayoutFeatureSwitch[];
  readonly whatsNew: {
    readonly unreadPages: ReadonlySet<string>;
    readonly markAllRead: () => void;
    readonly replay?: () => void;
  };
  readonly env: {
    readonly isMacOS: boolean;
    readonly tone: "dark" | "light";
    readonly reducedMotion: boolean;
    readonly entering: boolean;
  };
}
```

设计要点：
- **搜索复用宿主引擎**：暴露 `search(query)` 函数而非 `searchIndex.json` 原始文件，外部布局天然拥有拼音首字母与同义词检索，宿主也能自由演进索引结构。
- **窗口与平台语义清晰**：非 macOS 下插件渲染 `{windowControls}`，可拖拽空白区标 `data-tauri-drag-region`；macOS 红绿灯安全区通过 CSS 变量（如 `--settings-mac-traffic-width`）暴露。
- **不泄漏私有设置模型**：`featureSwitches` 只给功能开关状态和受控 `toggle()`，不传原始 `IslandSettings` 与 `setSettings`。

## 四、存储、IPC 与 Rust 窗口尺寸记忆泛化

### 1. 前端持久化（`fuyu-settings-layout`）

- 放宽 `fuyu-settings-layout` 为任意合法布局 ID 字符串（字符集 `[a-z0-9._:-]`，最长 64 字符），非法值回退 `"classic"`。
- **区分“配置偏好”与“当前生效布局”**：当用户选了外部布局 `foo:compact`，但该插件当前未安装、被禁用、加载超时或运行崩溃时，界面临时回退 `"classic"`，**不覆写 `localStorage`**；仅在用户主动通过「布局」菜单或逃生快捷键切换时才写入新值。这样可以避免插件热重载或版本升级期间无故重置用户的布局偏好。

### 2. Rust 侧泛化（`src/desktop/tauri/src/settings_window/`）

- `sizing.rs`：将 `enum SettingsLayout { Island, Classic }` 替换为透明新类型 `SettingsLayoutId(String)`，默认值为 `"classic"`；保留 `CLASSIC_WANTED`（`980×720`）与 `ISLAND_WANTED`（`1120×760`），其余布局使用前端传入的 `default_size`（经 `[min, screen - 2*margin]` 钳制，缺省 `CLASSIC_WANTED`）。
- `bounds.rs`：`LayoutSizes` 从两个具名字段 `{ island, classic }` 升级为 `BTreeMap<String, Size>`：
  - 现有 `settings-window.json`（`version: 2`）中的 `"sizes": { "island": ..., "classic": ... }` 与 `"layout": "classic"` **天然 100% 向后兼容**，无需迁移脚本或破坏旧版降级。
  - 限制最多保留最近使用的 16 个布局尺寸条目，防止反复试装布局插件导致文件膨胀。
- `mod.rs`：`set_settings_window_layout` 命令扩展为接受可选 `default_size: Option<Size>`（缺省字段兼容旧前端调用）。

## 五、冷启动时序、崩溃隔离与防「自锁」护栏

### 1. 冷启动时序控制

当前 `pluginRuntime("settings")` 由快捷键页 runner（[PluginShortcutOwners.tsx](/src/desktop/ui/windows/settings/PluginShortcutOwners.tsx)）间接拉起，时机太晚。调整为：

1. `SettingsWindow` 挂载首帧即主动调用 `pluginRuntime("settings")`。
2. 若记忆的是内置布局（`"classic"` / `"island"`）：**零等待**，沿用现有流程立刻渲染并 `showSettingsWindow()`。
3. 若记忆的是外部插件布局：进入最长 **`300ms`** 的短等待窗口（显著短于 Rust 侧 `600ms` 兜底显示 `SHOW_FALLBACK_DELAY`）：
   - `300ms` 内目标布局完成注册 → 静默同步尺寸后直接以该布局显示窗口，**零闪烁**。
   - `300ms` 超时仍未就绪 → 先以内置 `classic` 显示窗口，避免卡顿；待插件稍后注册完成时，若用户尚未手动操作切换布局，则平滑切入该布局。

```mermaid
sequenceDiagram
  participant Rust as Rust settings_window
  participant SW as SettingsWindow
  participant RT as pluginRuntime("settings")
  participant Plug as 第三方布局插件

  Rust->>SW: 创建隐藏窗口 (按上次记忆尺寸)
  SW->>RT: 立即启动连接 Node 宿主
  alt 记忆的是内置布局 (classic / island)
    SW->>Rust: set_settings_window_layout(id, animate=false)
    SW->>Rust: show_settings_window() (0ms 额外等待)
  else 记忆的是外部插件布局
    RT->>Plug: import() 并注册 settings.layout/v1
    alt 300ms 内就绪
      SW->>Rust: set_settings_window_layout(id, defaultSize, animate=false)
      SW->>Rust: show_settings_window() (无闪烁直达)
    else 超过 300ms 未就绪
      SW->>Rust: 先以 classic 显示窗口
      Plug-->>SW: 后续就绪 (若用户未手动切布局则过渡切入)
    end
  end
```

### 2. 独立崩溃边界与自动回退

- 为布局外壳增加独立的 `<SettingsLayoutBoundary>`（位于 `window-crash` 错误边界之内），不因布局插件报错触发整窗崩溃页。
- 一旦外部布局在渲染或生命周期中抛错：
  1. 当场将当前渲染布局降级为内置 `"classic"`；
  2. 在内容区顶部挂载一条宿主托管的警告条，说明“布局插件 `<名称>` 运行出错，已临时切回经典侧栏”，并提供「停用此插件」「打开插件监控」快捷按钮；
  3. 照常上报 `reportSlotError` 与前端崩溃诊断，进入插件自动停用计数。

### 3. 防「自锁」三重底线

布局插件即使没崩溃，也可能因作者失误把「布局」菜单或「插件」入口藏掉。必须由宿主提供插件无法绕过的三道保险：

1. **宿主级逃生快捷键**：在 `SettingsWindow` 捕获阶段监听固定快捷键 **`Cmd/Ctrl + Shift + L`**，无论当前处于哪个布局，按下即刻强制切回 `"classic"` 并持久化，同时给出轻提示。
2. **宿主兜底「布局」浮钮检测**：宿主传入的 `layoutSwitch` 根元素自带 `data-fuyu-layout-switch` 标记；外部布局挂载并完成首帧绘制后，若宿主检测到容器内不存在可见的 `[data-fuyu-layout-switch]`，则在窗口右上角安全区强制叠加一个最高层级的宿主兜底「布局」按钮。
3. **安全模式强制回退**：安全模式下始终锁定内置 `"classic"` 布局，不加载任何外部布局组件。

## 六、安全边界与市场审核策略

由于第 3 版客户端插件与设置窗口共享同一个 WebView DOM 与 React 运行时，设置布局插件天然作为父容器包裹全部设置页（包括 AI 服务 API 密钥、本机接口令牌、同步凭据、系统控制授权页等），风险面明显高于岛上小组件。

建议采取四层约束：

1. **密钥不回传原则不变**：沿用 E36.3.7 边界，所有已保存密钥在设置页中不回传明文，布局插件无法从 DOM 读取已有密钥；但用户正在键入的新密钥仍存在于输入框内，因此必须补充前端审核规则。
2. **`plugin-review` 静态审核红线**：对声明了 `settings.layout/v1` 的插件新增专用检查：
   - 禁止通过 `querySelector` / `getElementsBy*` / `MutationObserver` 探测或遍历 `{children}` 内部（特别是 `input[type="password"]`、`.settings-secret*`）；
   - 禁止在 `window` / `document` 捕获阶段全局监听 `input` / `keydown` / `paste` 事件采集非自身节点内容；
   - 禁止通过 CSS 隐藏宿主安全提示条或 `[data-fuyu-layout-switch]`。
3. **分级准入与显式知情**：
   - 实验阶段标注 `experimentalAs: "settings-layout/v1"`，仅在开启实验接口或开发者本地调试时启用；
   - 市场详情与安装确认弹窗中清晰展示作用域标签「定制设置窗口布局（包裹全部设置页）」。
4. **可观测性联动**：纳入 E88.3 插件监控（渲染报错计数、CPU/内存占用），异常时可一键二分排查与停用。

## 七、分阶段实施规划

| 阶段 | 内容 | 涉及范围 | 验收标准 |
|---|---|---|---|
| **Phase 1：插槽与内核泛化** | 1. 协议注册 `settings.layout/v1`（实验态）；<br>2. Rust `settings_window` 泛化 `SettingsLayoutId(String)` + `BTreeMap<String, Size>`；<br>3. 前端 `fuyu-settings-layout` 与 `LayoutSwitch` 动态读插槽；<br>4. 将内置 `classic` 与 `island` 迁入该插槽自举 | `packages/plugin-base/`、`src/desktop/ui/features/plugin-kernel/`、`src/desktop/ui/windows/settings/`、`src/desktop/tauri/src/settings_window/` | 内置两种布局行为、尺寸记忆、快捷搜索与全部既有设置回归页 100% 无回归；Rust 兼容读取旧版 `settings-window.json` |
| **Phase 2：冷启动、隔离与防自锁** | 1. `SettingsWindow` 主动拉起 `pluginRuntime("settings")` 并实现 `300ms` 等待窗口；<br>2. `<SettingsLayoutBoundary>` 崩溃降级与警告条；<br>3. `Cmd/Ctrl+Shift+L` 逃生快捷键 + 漏渲染 `layoutSwitch` 兜底浮钮 + 安全模式锁定 | `src/desktop/ui/windows/settings/`、`tests/regression/settings/`、`tests/unit/settings/` | 新增回归页覆盖：正常切换外部布局、超时回退、渲染抛错降级、漏渲染 `layoutSwitch` 自动补兜底按钮、逃生快捷键切回 |
| **Phase 3：作者工具链与首个示例验证** | 1. 补齐 `*.d.mts` 类型与 `docs/plugins/` 作者指南；<br>2. `plugin-review` 增加布局插件静态红线规则；<br>3. 编写 1 个真实示例/官方布局插件并在 Windows + macOS 真机验收，决定是否转正 | `packages/plugin-base/`、`packages/plugin-review/`、`packages/create-plugin/`、`docs/plugins/` | 外部作者能按文档独立打包并加载一个完整设置布局插件，通过 `plugin-cli check` 与双平台真机验收 |

## 八、已确认的 4 个设计决策（2026-12-09 用户拍板全按推荐执行）

1. **内置 `classic` 和 `island` 均迁入 `settings.layout/v1` 自举**：已通过 `src/desktop/ui/windows/settings/slots/layouts.tsx` 实现，并通过 `protectedIds: ["classic"]` 禁止外部插件替换内置默认兜底。
2. **实验准入与审核红线**：`settings.layout/v1` 在 `SLOTS` / `APP_INTERFACES` 标为 `experimental: true`，仅本地开发文件夹或内置插件声明 `fuyu.experimental: ["settings.layout/v1"]` 后可加载；`plugin-review` 已接入 4 项静态红线检查（敏感输入框探测、捕获级键盘/输入窃听、`MutationObserver`、CSS 隐藏宿主护栏）。
3. **受控开放 `featureSwitches`**：通过 `SettingsLayoutProps.featureSwitches` 提供只读状态与 `toggle()` 回调，不暴露内部 `IslandSettings`。
4. **示例布局验证**：在 `tests/regression/settings/settings-layout-plugin.tsx` 内置了完整的「命令顶栏（`@example/command-layout:command`）」外部布局插件端到端回归验收，覆盖搜索、功能开关、默认尺寸、300ms 冷启动等待与超时不丢失偏好、崩溃降级、漏渲染切换按钮兜底、`Cmd/Ctrl+Shift+L` 逃生与安全模式锁定。
