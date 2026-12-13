# 声明式跨端表面协议（`fuyu-view/v1`）

`fuyu-view/v1`（通过 `fuyu-plugin/view` 或仓库内 `@fuyu/plugin-view` 导入）是浮屿 v3 插件平台的统一声明式界面协议。它把原本分裂的命令视图（Command Views）、手机卡片（Mobile Cards）、托盘卡片（Tray Cards）以及未来的 GPUI 原生岛与桌面卡片收敛成**同一份纯 JSON 视图树（IR）**，由各端渲染器按自身能力矩阵原生绘制。

## 双轨定位：什么时候写 `fuyu-view/v1`，什么时候写 WebView React

> **官方推荐定位**：
> - **标准界面一律优先写 `fuyu-view/v1` 声明式视图**：快速面板（统一搜索二级页）、托盘卡片、手机远控卡片、轻量桌面卡片以及未来的 GPUI 原生岛页。一次编写、多端原生渲染、零 WebView 内存开销、天然免疫 CSS/DOM 冲突。
> - **仅复杂富交互界面使用 WebView React（`fuyu.client`）**：需要自定义画布（Canvas/WebGL）、复杂交互图表、实时音视频/提词器或强定制排版控件的插件页面与独立窗口。

浮屿不再新增 WebView 专属的自由 React 插槽；面向全端与未来 GPUI 原生壳层的新界面能力将持续沉淀在 `fuyu-view/v1` 中。

## 导入方式

```ts
import {
  VIEW_PROTOCOL_VERSION,
  SURFACE_CAPABILITIES,
  createViewDocument,
  metricBlock,
  listBlock,
  controlsBlock,
  stackBlock,
  viewAction,
  validateViewDocument,
  adaptViewForSurface,
} from "fuyu-plugin/view";
```

该子路径零外部运行时依赖，兼容 Node 宿主、浏览器预览器与移动端运行时。

## 公共词汇

### 1. 统一语义色（`ViewTone`）

6 个统一语义值：`neutral`、`accent`、`success`、`warning`、`danger`、`info`。

- 旧版 Command View 的 `"default"` 通过 `normalizeTone(tone)` 无损归一化为 `"neutral"`。
- 不在协议里硬编码 HEX 颜色，各端渲染器按主题令牌映射，切换浅色/深色主题自动适配。

### 2. 多语言文本（`ViewText`）

```ts
type ViewText = string | Readonly<Record<string, string>>;
```

例：`{ "zh-CN": "今日待办", en: "Today's Tasks" }`。使用 `resolveViewText(text, locale, fallback)` 按当前语言解析。

### 3. 统一图标（`ViewIcon`）

支持 4 种表达：

- 字符串内置图标名（例如 `"cloud-sun"`、`"rocket"`）或 `"emoji:🚀"`
- `{ name: "cloud-sun" }`
- `{ emoji: "🚀" }`
- `{ url: "assets/icon.png" }`（或 `https://...`、`data:image/png;base64,...`；校验器自动拦截 `javascript:`、`file:`、`data:image/svg+xml` 与 `..` 路径穿越）

### 4. 统一动作描述符（`ViewAction`）

```ts
{
  id: "open-doc",
  title: { "zh-CN": "打开文档", en: "Open docs" },
  icon: { name: "book-open" },
  tone: "accent",
  primary: true,
  destructive: false,
  shortcut: "mod+o",
  confirm: { title: "确认执行？", message: "此操作将同步数据", confirmLabel: "继续" },
  safetyLevel: "write", // 可选；缺省时由 actionSafetyLevel() 自动推断
  dispatch: { kind: "command", command: "docs.open", args: { id: "intro" } },
}
```

`dispatch` 支持 5 种标准分发类型：

| `kind` | 必填字段 | 语义 |
|---|---|---|
| `command` | `command`, `args?` | 调用本插件声明在 `fuyu.commands[]` 中的命令 |
| `callback` | `action`, `payload?` | 回调当前视图/面板的处理函数（如 `onAction` 或手机端方法） |
| `copy` | `text` | 由宿主直接复制到剪贴板，不唤醒插件 |
| `openUrl` | `url` | 由宿主用系统浏览器打开 `http:` / `https:` 链接 |
| `intent` | `payloadType`, `data` | 将带类型的语义载荷移交给支持该类型的下游插件 |

## 7 种分级视图原语（`ViewBlock`）

| 原语 `type` | 用途 | 核心字段 |
|---|---|---|
| `metric` | 大数字/KPI/状态卡（替代旧 `status` 卡） | `value`, `label`, `caption?`, `icon?`, `tone?`, `trend?`, `progress?`, `staleAfterMs?`, `actions?` |
| `list` | 结构化列表 | `searchBar?`, `sections` 或扁平 `items`（每项含 `id`, `title`, `subtitle?`, `icon?`, `accessories?`, `detail?`, `actions?`） |
| `grid` | 网格磁贴 | `columns?: 3\|4\|5\|6`, `aspect?`, `sections` 或 `items`（`content` 为 `ViewIcon \| { color }`） |
| `detail` | Markdown 详情 + 元数据 | `markdown`, `metadata?`, `actions?` |
| `form` | 声明式表单（宿主本地管输入法，提交时回传终值） | `fields`（`text\|textarea\|number\|checkbox\|select\|date`）, `values?`, `submitLabel?`, `submitAction?`, `actions?` |
| `controls` | 轻量交互控件组 | `items`：`button` / `toggle` / `slider`，每项绑定状态与 `ViewAction` |
| `stack` | 轻量布局容器（面向 GPUI 原生岛页与桌面卡片） | `direction: "vertical" \| "horizontal"`, `gap?`, `children: ViewBlock[]`（嵌套深度 ≤ 4） |

## 校验规则与安全上限（`validateViewDocument`）

在推送给宿主前可调用 `validateViewDocument(doc)`（或 `validateViewBlock(block)`）：

- 单文档序列化体积 ≤ 1 MB（`VIEW_LIMITS.bytes`）
- 节点总数 ≤ 500（`VIEW_LIMITS.maxNodes`）
- `stack` 最大嵌套深度 ≤ 4（`VIEW_LIMITS.maxDepth`）
- `list` / `grid` 最多 20 节、500 条；每项最多 3 个附件、10 个动作
- `detail.markdown` ≤ 100,000 字符；`form.fields` ≤ 30；`controls.items` ≤ 12
- 所有 `openUrl`、`metadata[].link.url` 与图标 URL 严格执行安全协议检查，拦截 `javascript:`、`file:` 与 SVG data URI

## 5 大渲染器能力矩阵与无歧义降级规范

`SURFACE_CAPABILITIES` 预定义了 5 个目标渲染器的能力档案：

| 表面 `id` | 支持的原语 | 列表上限 | 控件类型与上限 | 动作分发 | 特殊能力 |
|---|---|---:|---|---|---|
| `command-palette` | 全部 7 种 | 500 条 / 20 节 | `button`/`toggle`/`slider`（≤12） | 全部 5 种 | 搜索栏、右侧详情、快捷键、`confirm` |
| `tray` | `metric` / `list` / `controls` | 5 条（拍平） | 仅 `button`（≤4） | `command`/`copy`/`openUrl` | 轻量弹窗，无确认框/快捷键/`staleAfterMs` |
| `mobile` | `metric` / `list` / `controls` | 50 条（拍平） | `button`/`toggle`/`slider`（≤12） | `command`/`callback`/`openUrl` | 保留 `staleAfterMs` 并自动标注 `safetyLevel`（`read`/`write`/`control`） |
| `island-gpui` | 全部 7 种 | 200 条 / 20 节 | `button`/`toggle`/`slider`（≤12） | 全部 5 种 | 原生 GPUI 岛页，支持 `stack`（≤4 层）与流式 diff |
| `desktop-card` | `metric` / `list` / `controls` / `stack`（≤2 层） | 12 条 / 4 节 | `button`/`toggle`（≤6） | `command`/`callback`/`copy`/`openUrl` | 轻量声明式桌面卡片，支持 `staleAfterMs` |

### `adaptViewForSurface(doc, surface, opts?)` 透明降级

所有端内渲染与预览统一通过 `adaptViewForSurface` 裁剪，**绝不静默丢字段**。返回值 `{ view, warnings, downgraded }` 会把每处裁剪原因记入 `warnings`：

- `stack-flattened` / `stack-depth-clamped`：不支持 `stack` 的表面（托盘、手机）自动拍平提取首块；超出嵌套上限的桌面卡片截断深层容器。
- `block-downgraded`：托盘、手机、桌面卡片遇到 `grid`/`detail`/`form`（或全部控件被过滤后的 `controls`）时，自动降级为携带主动作的 `metric` 摘要入口卡。
- `control-kind-unsupported` / `controls-truncated`：托盘移除 `toggle`/`slider`、桌面卡片移除 `slider` 并明确告警。
- `sections-flattened` / `items-truncated` / `actions-truncated`：超出上限时优先保留 `primary` 动作与前部条目并报告丢弃数量。
- `dispatch-unsupported` / `shortcut-omitted` / `confirm-omitted` / `stale-after-omitted` / `rich-icon-omitted`：按表面能力显式剥离并记录字段路径。

## 兼容旧版词汇（双向适配器）

为平滑迁移既有 `commands.view`、`fuyu.mobile/v1` 与 `tray-menu.card/v1`，`@fuyu/plugin-view` 提供双向适配器：

- `fromCommandView(legacyView)` / `toCommandView(viewDoc)`
- `fromMobileCard(legacyCard)` / `toMobileCard(viewDoc, locale)`
- `fromTrayCard(legacyCard)` / `toTrayCard(viewDoc, locale)`

## 用 `fuyu-plugin preview` 多表面实时预览

在插件目录里放置示例视图文件（支持 `shots/views.json`、`shots/views.ts` / `.mjs`，或 `package.json` 的 `fuyu.previewViews`）：

```ts
// shots/views.ts
import { createViewDocument, metricBlock, stackBlock, listBlock, viewAction } from "fuyu-plugin/view";

export const views = [
  createViewDocument(
    stackBlock({
      direction: "vertical",
      children: [
        metricBlock({ value: "24°C", label: { "zh-CN": "上海", en: "Shanghai" }, tone: "accent" }),
        listBlock({
          items: [
            {
              id: "refresh",
              title: { "zh-CN": "刷新天气", en: "Refresh weather" },
              actions: [viewAction({ id: "refresh", title: "刷新", dispatch: { kind: "command", command: "weather.refresh" } })],
            },
          ],
        }),
      ],
    }),
    { id: "weather", title: { "zh-CN": "天气", en: "Weather" }, staleAfterMs: 600_000 },
  ),
];
```

然后运行预览命令：

```sh
npx fuyu-plugin preview --surface tray --open
```

`--surface` 可选 `command-palette`、`tray`、`mobile`、`island-gpui`、`desktop-card`。生成的预览页顶部内置 5 表面一键切换器，并在右侧实时列出 `adaptViewForSurface` 给出的每一条降级提示与安全档位。
