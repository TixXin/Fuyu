---
status: implemented
last_reviewed: 2026-12-09
issue: 1863
---

# 收起条自定义扩展方案：三区居中、让位策略、悬浮长条与内置时钟

> 状态：**已完成**（任务 C253 已归档），现行约定见 [collapsed-bar.md](../../design/collapsed-bar.md)。

对应 GitHub Issue：[TixXin/Fuyu#1863](https://github.com/TixXin/Fuyu/issues/1863)（《请支持一下其他模块在收起条上居中排布》）。

本方案聚焦「收起条的自定义能力范围不足」这一系统性问题，在复用现有 C156（岛屿布局）、C160（内容自适应窄宽）、C192（宽度上限放开至显示器可用宽）和 `BarMirror`（真实镜像）的基础上，给出**真三区居中、动态任务让位、顶部悬浮长条（宽度模式 + 高度档位）、本体内置轻量时钟**的完整设计及分期落地计划。

---

## 1. 背景与问题诊断

### 1.1 用户原始诉求（#1863）

- **居中排布**：希望其他模块（不仅是中心图案）也能放在收起条正中，「居左也不是，居右也不是，太别扭了」。
- **顶部悬浮长条**：希望支持将收起条做成「长条状浮在显示器上方」。
- **内置时间 + 任务让位**：希望时间显示能成为本体附带功能并默认居中，且「有任务的时候可以自由选择消失、居左让位、居右让位」。

### 1.2 代码现状的 5 处结构性短板

通读收起条渲染与设置编辑器链路后，痛点并非漏了某一个开关，而是当前自定义模型本身存在 5 个边界限制：

| 维度 | 当前实现 | 导致的体验局限 |
|---|---|---|
| **1. 车道模型锁死** | `CollapsedZone = "left" \| "right"`（`src/desktop/ui/lib/settings/collapsedItems.ts`）；设置页虽然画了四条车道，但 `center` 被写死为只读的 `CENTER_ITEMS = ["center", "todos-count"]`（`src/desktop/ui/windows/settings/island-layout/centerItems.ts`），拖入任何项都会触发 `denyCenter` 拒绝；右键菜单 `ChipMenu.tsx` 亦无「中间」选项 | 任何普通模块（时钟、天气、番茄钟、下班倒计时、音乐、系统监控、用量环等）都无法居中 |
| **2. 两套割裂渲染层** | 收起项走 `island.collapsed/v1` 排在左右两侧；中央区域硬编码由 `IslandSummary`（`island.line/v1`）与绝对定位的 `slots.center`（`island.collapsed-center/v1`）霸占（`IslandCollapsedBar.tsx`） | 有摘要文字时居中内容只能硬编码消失，无法退让到左/右侧；摘要文字除歌词特例 `.island__lyric--center` 外一律左对齐 |
| **3. 强制破坏对称的固定元素** | 最右侧的快速贴边收起灰点 `island__quiet-button` 硬编码在 JSX 末尾（`IslandCollapsedBar.tsx:238-249`），不在编排体系中，不能隐藏也无法移位 | 即使用户拿掉左侧水母、只保留单一模块，右侧仍固定多出 12px + gap 的占位，永远无法视觉绝对对称 |
| **4. 宽度与高度模型单一** | 虽已通过 C192 把最大宽度放开到显示器可用宽（`layout.ts`、`geometry.rs`），但设置仅提供相对内容宽度的增量偏移 `collapsedWidthExtra`（`+N px`），无定宽/屏宽占比模式；高度锁死 `COLLAPSED_ISLAND_HEIGHT = 38px` | 无法获得宽度恒定不跳变的「顶部悬浮长条 / 状态栏」；任务或通知进出时条宽反复伸缩 |
| **5. 时钟门槛高、设置割裂** | 时间显示仅在官方 v3 插件 `world-clock` 中，需手动安装且必须先添加至少一个城市（`plugins/v3/official/world-clock/src/island.tsx:119-120` 中 `primaryCity` 为空即 `return null`），不能直接显示本地时间；收起条设置分散在「外观」「岛屿布局」「岛上显示」三页 | 只想在顶部居中看个本地时间链路太长；配齐整个收起条需要在多页间来回跳转 |

### 1.3 可直接复用的底层能力

- **真居中测宽公式已在位**：`src/desktop/ui/windows/island/collapsedContent.ts` 的 `contentNeed` 已实现 `center + 2 * Math.max(padStart + left, padEnd + right)` 对称留白公式。
- **全屏宽舞台已在位**：C192 已将前端 `maxCollapsedBarWidth` 与 Rust 端 `max_collapsed_width` / `stage_width_for` 放开至当前显示器可用宽度。
- **四车道编辑器与真岛镜像已在位**：C156.5 已搭好 `CollapsedLanes`、`IslandBarPreview` 和 `BarMirror` 真实 DOM 镜像框架，只需把 `center` 车道从只读解锁为可读写并补齐中区命中区。

---

## 2. 总体设计原则与目标能力全景

### 2.1 四条设计原则

1. **统一抽象，不为单个模块写特判**：「居中」与「有任务时让位（消失 / 居左 / 居右 / 共存）」面向**所有**可放入中间车道的内置项与 v3 插件项生效，时钟只是最典型的受益者。
2. **正交解耦，不膨胀形态枚举**：不新增与 `top`/`pill` 语义打架的第 4 种 `islandForm`，而是把**宽度模式（自适应 / 固定宽 / 屏宽长条）**和**高度档位**与现有形态正交组合。
3. **向后兼容，老用户零破坏**：`fuyu-collapsed-items` 保持 `version: 1`；所有新增 `IslandSettings` 字段均带保守默认值（完全维持当前外观），旧版备份与跨设备同步不报错。
4. **入口收敛，沿用 C156 原则**：功能页只管功能，岛上的排布、让位、宽度模式与样式集中在「岛屿布局 → 收起条」可触达（并与「外观」双向联动同一份设置）。

### 2.2 自定义范围「现状 vs 目标」全景矩阵

| 自定义维度 | 现状 | 目标方案 | 所属阶段 |
|---|---|---|---|
| **收起项区域** | 左 / 右 / 小面板 / 隐藏（中间锁死） | **左 / 中 / 右 / 小面板 / 隐藏**（任意项可进中间并排序） | Phase 1 |
| **中心图案归属** | 硬编码占中间，阻止拖入其他项 | 纳入中间车道常规编排，可与其他项同区排布或拿下 | Phase 1 |
| **有文字时居中项让位** | 硬编码直接消失 | 可选：**暂时隐藏 / 退到左侧 / 退到右侧 / 宽条共存** | Phase 1 / 2 |
| **摘要文字对齐** | 仅歌词可居中，其余强制左对齐 | 统一支持 **左对齐 / 居中**（兼容迁移旧 `lyricsIslandCenter`） | Phase 1 |
| **最右快速收起灰点** | 强制显示（无会话数时），不可隐藏 | 新增开关可关闭，消除强制右偏 | Phase 1 |
| **收起条宽度模式** | 仅自适应 + 像素增量偏移 | **自适应 / 固定宽度（px）/ 顶部长条（屏幕占比 50%–100%）** | Phase 2 |
| **收起条厚度/高度** | 锁死 38px（仅靠整岛缩放） | 预设三档：**紧凑 30px / 标准 38px / 宽松 44px** | Phase 2 |
| **本地时钟** | 无内置，仅 `world-clock` 插件（需加城市） | **本体内置轻量「时钟」收起项**（默认推中）+ 修 `world-clock` 本地时间 | Phase 2 |
| **插件默认落位建议** | 插件项一律默认放右侧 | `island.collapsed/v1` 可选声明 `defaultZone`（首次落位参考） | Phase 3 |

---

## 3. 架构设计一：收起条「真三区（左 / 中 / 右）」编排模型

### 3.1 数据模型升级与兼容性

`src/desktop/ui/lib/settings/collapsedItems.ts`：

```ts
export type CollapsedZone = "left" | "center" | "right";
export type CollapsedPlacement = {
  id: string;
  zone: CollapsedZone;
  hidden?: boolean;
  shelf?: boolean;
};
```

- **版本兼容**：`COLLAPSED_ITEMS_KEY`（`fuyu-collapsed-items`）保持 `version: 1`，仅放宽 `isPlacement` 允许 `zone === "center"`。
  - 老数据读取：所有既有 `left` / `right` 项原样生效，零迁移成本。
  - 降级读取：旧版岛屿遇到 `zone: "center"` 的条目会被 `isPlacement` 过滤，自动按 `defaultSlot` 落回默认侧，不会崩溃或清空整份布局。
- **特殊内置项收敛**：
  1. **`center-pattern`（中心图案）**：
     - 注册进入收起条编排视图（id 为 `"center-pattern"` 或沿用设置页的 `"center"`，推荐在 `collapsedItems` 中以 `"center-pattern"` 统一表示，与 `CENTER_ITEMS` 解耦；仅当 `center-pattern` 内置插件开启时出现在车道中）。
     - 默认位于 `center` 车道首位；用户可将其拖到 `left` / `right`、拿下来（等价于关闭中心图案或在收起条隐藏）、或与时钟/天气等项一起放在 `center` 车道内排序。
     - 保留原有 `useCenterDecor` 提供的「桌宠/水母作 Agent 图标」能力（该能力仅看插件是否启用，不因中心图案被移出而损坏）。
  2. **`todos-count`（剩余待办数）**：
     - 本质属于「摘要文字行（`island.line/v1`）」的最低优先级空闲文案，不属于图标类收起项。
     - 解锁 `center` 车道后，不再把它硬塞在中间车道芯片里冒充图标；其样式开关（空闲时显示剩余待办数）仍留在样式区「摘要文字 / 待办」或「岛上显示 → 文字顺序」里，避免语义混淆。
  3. **`quiet-button`（最右快速贴边收起灰点）**：
     - 在 `IslandSettings` 新增 `collapsedShowQuietButton: boolean`（默认 `true`）。关闭后最右侧不渲染 `.island__quiet-button`，确保纯居中布局左右两侧真正 0 偏移对称。

### 3.2 收起条渲染结构与数学真居中

```mermaid
flowchart TD
    A["IslandCollapsedBar 渲染"] --> B{"是否为刘海模式 (notch !== null)?"}
    B -- 是 --> N["刘海两翼模式<br/>centerUnits 自动前置到 right 翼<br/>摘要文字走 notchText / notch-drop"]
    B -- 否 --> C{"当前是否有强中断或活跃摘要文字?"}
    C -- "否（空闲态）" --> D{"是否存在可见 centerUnits?"}
    D -- "是（真三区态）" --> E["CSS Grid 三列等翼布局<br/>minmax(0,1fr) | auto | minmax(0,1fr)<br/>左翼靠左 · 中区数学居中 · 右翼靠右"]
    D -- "否（纯左右态）" --> F["原 Flex 布局<br/>left | open-button(flex:1) | right"]
    C -- "是（有文字/任务/通知）" --> G{"冲突级别与 collapsedCenterConflict 策略"}
    G -- "强中断 (notice/alert/preview/peek)" --> H["摘要占满中区<br/>centerUnits 临时隐藏"]
    G -- "常驻摘要 + hide" --> H
    G -- "常驻摘要 + left" --> I["centerUnits 临时并入左翼末尾<br/>摘要占中间 (Flex)"]
    G -- "常驻摘要 + right" --> J["centerUnits 临时并入右翼最前<br/>摘要占中间 (Flex)"]
    G -- "常驻摘要 + coexist 且宽度够" --> K["CSS Grid 三列布局<br/>左翼: leftUnits + 摘要文字<br/>中区: centerUnits 绝对居中<br/>右翼: rightUnits"]
    G -- "常驻摘要 + coexist 但宽度不足" --> H
```

**为什么空闲真三区态选用 CSS Grid `minmax(0, 1fr) auto minmax(0, 1fr)` 而不是继续用 `position: absolute; left: 50%`？**

1. **永不重叠**：`position: absolute` 必须依赖 `useCenterClearance` 在渲染后轮询 `getBoundingClientRect()` 并通过 `data-crowded` 突然藏掉中区，体验割裂；Grid 三列由浏览器原生排版引擎保证左、中、右物理隔离。
2. **数学绝对居中**：左右两列共享 `minmax(0, 1fr)`，只要两列实际内容宽都不超过 `(barWidth - centerWidth) / 2`，中区精确落在收起条几何正中。
3. **空白交互完整保留**：
   - 将整个 `.island__collapsed` 背景层或三列内的空白区域绑定 `OPENS_BAR` 属性与 `useWindowDragGesture`，确保无论点击左/中/右哪个空白处都能展开岛屿、按住拖拽都能移动岛屿，不丢键盘焦点和 `aria-expanded` 语义。
   - `.island__center-group` 内若是静态展示项（如中心图案、无独立 `opens` 的时钟），点击同样冒泡打开 `homePage`；若带有 `opens`（如点击时钟打开日历、点击音乐打开音乐页），由现有 `OpensPage` 拦截跳转目标页。

### 3.3 宽度测算与 `+N` 溢出升级

1. **自适应测宽（`collapsedContent.ts`）**：
   - `measureCollapsedContent(bar)` 同时测量三列自然宽：`leftWidth`、`centerWidth`、`rightWidth`。
   - 当存在可见 `centerUnits` 且无摘要文字时：
     - `contentNeed = Math.ceil(centerWidth + 2 * Math.max(padStart + leftWidth, padEnd + rightWidth))`（沿用现有对称公式，确保左右留白一致、岛宽优雅撑开）。
     - 若 `leftWidth === 0 && rightWidth === 0`（如用户只放了一个居中时钟且关掉了收起圆点），退化为 `padStart + centerWidth + padEnd`，无缝兼容 C160 的紧凑小胶囊形态。
2. **三区溢出折入 `+N`（`usePillOverflow.ts` & `collapsedOverflow.ts`）**：
   - 当 `barCap`（屏幕可用宽、固定宽或任务栏 520px 上限）装不下全部三区单元时，按**保护中区核心项**的优先级顺序依次折入 `+N`：
     1. 优先折入较宽一侧翼的末尾单元（平衡两翼，尽量维持中区绝对居中不被挤偏）。
     2. 再依次折入另一侧翼的末尾单元。
     3. 若左右翼都已折空仍放不下中区，再从 `centerUnits` 末尾折入 `+N`。
   - 被折入 `+N` 的中区项同样写入 `fuyu-collapsed-overflow`，在设置页「中间」车道里照常标出「放不下，后面的收进 +N」。

### 3.4 多形态降级对照表

| 岛屿当前形态 | 中区项目行为 | 说明 |
|---|---|---|
| **贴顶（`top`） / 悬空药丸（`pill`）** | 完整三区真居中 + 冲突让位 | 主场景，支持所有宽度模式 |
| **刘海（`notch`）** | 自动归入**刘海右翼最前**（位于原有右侧项之前） | 物理摄像头遮挡正中；与现有 `notchHint.center` 文案一致，不丢失项目 |
| **Win11 任务栏吸附（`taskbar`）** | 完整三区居中，但宽度受任务栏空位 / 520px 钳制 | 放不下时按三区优先级折进 `+N` |
| **屏幕侧边（`side-left` / `side-right`）** | 不渲染收起条，维持现有竖向侧边栏 | 无影响 |

---

## 4. 架构设计二：中区动态让位策略与摘要文字对齐

### 4.1 冲突让位策略（`collapsedCenterConflict`）

新增设置字段：`collapsedCenterConflict: "hide" | "left" | "right" | "coexist"`（默认 `"hide"`）。

为避免紧急弹窗和常驻任务互相打架，把中区动态内容划分为**两个层级**：

- **Level 1 强中断内容**（临时抢占，时效短）：
  - `notice`（首用提示、置顶层级提示、更新提示）
  - `activeAlert`（音量、亮度、设备插拔条）
  - `preview`（QQ / 微信 / 邮件 / 插件一行消息预览）
  - `peekLine`（带 `drop: true` 的短时展示，如截图预览）
  - **规则**：Level 1 触发时，为保证关键提醒可读性，中区始终完整展示中断内容，`centerUnits` 一律临时隐藏；中断结束后自动复原。
- **Level 2 常驻摘要文字**（持续时间长，用户最在意的「有任务时」场景）：
  - 会议倒计时、Agent 运行/等待会话标题、歌词、进行中待办标题、空闲待办数、浮屿品牌名（`showTitle`）
  - **规则**：严格按 `collapsedCenterConflict` 执行：
    - **`hide`（暂时隐藏，默认）**：`centerUnits` 临时隐去，摘要文字占中区。
    - **`left`（退到左侧）**：`centerUnits` 临时并入左翼末尾（位于原左侧项之后、摘要文字之前），摘要文字占中间；摘要消失后自动回到正中。
    - **`right`（退到右侧）**：`centerUnits` 临时并入右翼最前（位于摘要文字之后、原右侧项之前），摘要文字占中间；摘要消失后自动回到正中。
    - **`coexist`（保持居中，文字移至左翼）**：
      - 仅当当前可用左翼剩余空间（`barWidth / 2 - centerWidth / 2 - padStart - leftWidth - gap`）≥ `COEXIST_MIN_TEXT_WIDTH`（建议 `110px`）时生效：中区稳坐绝对正中不动，摘要文字放在左翼紧跟现有左侧项之后（单行省略）。
      - 当处于自适应窄条或宽度不足 `110px` 时，自动优雅降级为 `hide`（在设置项提示中明确告知「需要较宽的收起条或长条模式，空间不足时自动暂时隐藏」）。

### 4.2 摘要文字统一对齐（`collapsedTextAlign`）

- 新增字段：`collapsedTextAlign: "left" | "center"`（默认 `"left"`，维持老用户外观不变）。
- **与旧 `lyricsIslandCenter` 的整合**：
  - 当前仅有歌词支持居中（`lyricsIslandCenter`，默认 `false`）。
  - 新建统一设置「摘要文字对齐：靠左 / 居中」，作用于待办标题、待办数、Agent 会话、会议倒计时、歌词和品牌名（`.island__summary-row` 在 `data-align="center"` 时使用 `justify-content: safe center` 且 `transform-origin: center`）。
  - 兼容迁移：读取旧设置时若未显式设置过 `collapsedTextAlign` 且 `lyricsIslandCenter === true`，保持歌词居中不回退；音乐设置页原「岛上歌词居中」保留或指向新统一开关并标注覆盖全部摘要文字。

### 4.3 动效规范（对齐 `docs/design/motion.md`）

- **居中项隐显**：使用 `--motion-base`（`180ms`）`opacity` 淡入淡出，禁止对含文字的时钟/芯片做旋转或大幅缩放（防止字体发虚）。
- **退让到左/右（`left` / `right`）**：切换时由原位轻量淡出 + 新位轻量淡入（或仅在 `prefers-reduced-motion: no-preference` 且单行无文字抖动时使用 4px 方向轻移），减少动效模式下退化为即时切换 / 纯淡入。

---

## 5. 架构设计三：宽度模式、顶部悬浮长条与紧凑高度

### 5.1 正交解耦：岛屿形态 × 宽度模式

不新增第 4 种 `islandForm`，让用户用两个正交维度自由组合出所有主流桌面顶部形态：

| `islandForm` \ `collapsedWidthMode` | `auto`（随内容自适应，默认） | `fixed`（固定宽度 px） | `strip`（顶部长条，按屏宽占比） |
|---|---|---|---|
| **`top`（贴顶）** | 经典贴顶灵动岛 | 固定宽贴顶条 | **贴顶顶栏 / 菜单栏风**（100% 满宽时自动隐藏两侧反圆角耳朵） |
| **`pill`（悬空药丸）** | 悬空胶囊岛 | 固定宽悬空胶囊 | **悬浮圆角长条**（直接命中 #1863「收起成长条状浮在显示器上面」） |
| **`notch`（刘海）** | 自动忽略宽度模式，沿用刘海两翼 | 自动忽略（设置置灰提示） | 自动忽略（设置置灰提示） |

### 5.2 新增字段与参数边界

```ts
export type CollapsedWidthMode = "auto" | "fixed" | "strip";
export type CollapsedHeightPreset = "compact" | "standard" | "tall";
```

| 字段 | 类型与范围 | 默认值 | 同步策略 | 说明 |
|---|---|---|---|---|
| `collapsedWidthMode` | `"auto" \| "fixed" \| "strip"` | `"auto"` | `sync` | 收起条宽度模式 |
| `collapsedFixedWidth` | `number`（`220` ~ 当前屏 `maxCollapsedBarWidth`） | `480` | `local` | 固定宽度模式下的目标宽度（逻辑 px）；换小屏时按屏宽实时钳位，不覆写存值 |
| `collapsedStripPercent` | `number`（`50` ~ `100`，步长 `1`） | `85` | `local` | 顶部长条占当前显示器工作区宽度的百分比；提供 `70% / 85% / 96% / 100%` 快捷档 |
| `collapsedHeightPreset` | `"compact" \| "standard" \| "tall"` | `"standard"` | `sync` | 对应 `30px` / `38px` / `44px`；长条态下选 `compact` 可避免压住应用标题栏 |

### 5.3 宽度计算、拖拽联动与安全边界

1. **`collapsedWidth.ts` 计算优先级**：
   - 若 `notch !== null` 或 `onTaskbar`：沿用原自适应路径，忽略 `fixed`/`strip`。
   - 若 `collapsedWidthMode === "strip"`：目标宽 = `Math.min(barCap, Math.floor(roomWidth * (collapsedStripPercent / 100) / collapsedScale))`（100% 时贴齐屏幕工作区，去除 `2 * MAX_TOP_FILLET_RADIUS` 预留）。
   - 若 `collapsedWidthMode === "fixed"`：目标宽 = `Math.min(barCap, Math.max(MIN_FIXED_COLLAPSED_WIDTH, collapsedFixedWidth))`。
   - 若 `collapsedWidthMode === "auto"`：完全沿用现有 `collapsedWidth` + `collapsedWidthExtra` 逻辑。
   - **关键收益**：在 `fixed` 和 `strip` 模式下，待办切换、切歌、普通通知到来时**条宽保持恒定，不反复伸缩跳动**；只有在收到需要换行展开的长消息时（`summaryGrow.height`）才向下平滑增高。
2. **与岛屿边缘拖拽（`useIslandResize.ts`）联动**：
   - `auto` 模式：拖左右边缘继续改 `collapsedWidthExtra`（不变）。
   - `fixed` 模式：拖左右边缘直接实时更新 `collapsedFixedWidth`。
   - `strip` 模式：拖左右边缘按当前屏宽实时换算并更新 `collapsedStripPercent`（吸附到 60% / 70% / 80% / 85% / 90% / 96% / 100%）。
3. **满宽贴顶细节与窗口按钮避让**：
   - `islandForm === "top"` 且 `collapsedWidthMode === "strip"` 且 `collapsedStripPercent >= 99` 时：
     - CSS 自动将 `--island-top-fillet-size: 0`（取消两侧反圆角耳朵，避免超出屏幕边界），底部圆角收敛为小圆角或直角（如 `0` / `8px`），呈现干净的顶部通栏外观。
   - **安全留白提示**：Windows 上 100% 满宽贴顶且置顶会覆盖最大化窗口右上角的最小化/最大化/关闭按钮（macOS 会贴近系统菜单栏）。因此：
     - `strip` 默认占比定为 **`85%`**（居中悬浮，天然避开窗口四角按钮）。
     - 当用户把滑块拉过 `92%` 时，设置行下方显示一行轻提示：「接近屏幕满宽时可能遮挡最大化窗口顶角按钮，建议配合悬空/贴边隐藏或快捷键使用」。
     - 首版**不做** Windows AppBar 工作区挤占（`SHAppBarMessage` 侵入性高、与全屏游戏/多屏兼容性风险大，后续按实际需求再单独评估）。
4. **Rust 端最小改动（仅高度档位涉及）**：
   - 宽度方面 C192 已放开到屏幕可用宽，`stage_width_for` 与命中区会自动跟随。
   - 高度方面 `src/desktop/tauri/src/island/geometry.rs` 当前 `grown_collapsed_height` 把下限钳在 `COLLAPSED_ISLAND_HEIGHT (38.0)`；改为允许基准收起高度下限放宽到 `MIN_COLLAPSED_ISLAND_HEIGHT = 28.0`（范围 `28.0..=140.0`），并同步核对 `IslandCollapsedBar.css` 中元素最大高度（`compact` 30px 下用量环/图标自动微缩到 20px，保持垂直居中与呼吸感）。

---

## 6. 架构设计四：内置轻量「时钟」与 `world-clock` 分工

### 6.1 为什么内置而不是只靠插件？

| 对比项 | 本体内置轻量「时钟」（选定） | 仅依赖 `world-clock` 插件 |
|---|---|---|
| **开箱门槛** | 零安装；在「岛屿布局 → 收起条」直接拖上去就能用 | 需去插件市场搜并安装，且先添加城市 |
| **定位清晰度** | 专注「本地当前时间 / 日期 / 星期」，极简省电 | 专注「多城市跨时区对比、昼夜图标、时差」 |
| **维护成本** | 归入 `src/desktop/ui/features/system-widgets/`，复用电池项同类模式，代码约 150 行 | 仍需补本地时间逻辑 + 市场引导 |

### 6.2 内置时钟项技术设计

参照现有内置电量项（`src/desktop/ui/features/system-widgets/BatteryChip.tsx` + `batteryPrefs.ts` + `plugin/island.tsx` + `plugin/settings.tsx`）：

- **收起项 ID**：`"clock"`
- **默认落位**：`DEFAULT_ORDER` 中声明 `{ id: "clock", zone: "center" }`；加入 `HIDDEN_BY_DEFAULT`（老用户升级后不突然多出一个时钟打扰原布局，新用户在「可以放上去」一栏点 `+` 或拖入收起条即刻上岛，且默认落位就是「中间」）。
- **独立偏好存储**：`fuyu-clock-prefs`（进 `BACKUP_KEYS` 与同步白名单 `sync`）：

```ts
export type ClockFormat = "system" | "24h" | "12h";
export type ClockDateMode = "none" | "short" | "weekday" | "dateWeekday";
export type ClockClickAction = "calendar" | "none";

export type ClockPrefs = {
  format: ClockFormat;        // 默认 "24h"
  showSeconds: boolean;       // 默认 false
  dateMode: ClockDateMode;    // 默认 "none"
  clickAction: ClockClickAction; // 默认 "calendar"
};
```

- **渲染与省电细节**：
  - 使用 `font-variant-numeric: tabular-nums` 等宽数字，时间跳秒/跳分时宽度**完全稳定不抖动**。
  - `showSeconds === false` 时按「距离下一整分钟的毫秒数」精准对齐刷新（每分钟仅 1 次 render，不每秒唤醒 WebView）；开启秒时才启用 1000ms 对齐；窗口隐藏、展开或贴边收起时暂停定时器（沿用 `usePageHidden` / `paused`）。
  - 样式调节直接挂载到 `islandItemStyles`（`id: islandItemStyleId("clock")`），在「岛屿布局 → 收起条 → 样式」卡片内一步配置，不用去别处找。
  - 点击行为默认打开日历页（若日历功能关闭则回退打开 `homePage`）。

### 6.3 官方 `world-clock` 插件同步修复

顺手修复 `plugins/v3/official/world-clock/src/island.tsx`：
- 当 `settings.showInBar` 开启且 `state.cities` 为空（或用户勾选「收起条显示本地时间」）且 `settings.showLocal` 开启时，直接展示本地时区时间，不再 `return null`。
- 装了 `world-clock` 的用户同样可以把 `world-clock-bar` 拖进 `center` 车道，享受完整的居中与让位能力。

---

## 7. 设置页交互、实时镜像与入口收敛

### 7.1 「岛屿布局 → 收起条」（`islandLayout`）改造方案

沿用 C156.5 的简洁单色分区风格，不做花哨画布，重点把**原来被锁死的交互解开**并**补齐缺失的中区/长条控制**：

```text
┌──────────────────────────────────────────────────────────────────────────┐
│  [ 顶部实时镜像 BarMirror / 示意图 IslandBarPreview ]                      │
│  ┌────────────────────────────────────────────────────────────────────┐  │
│  │  (水母)                [ 18:54 ]               (音乐) (用量环) (+1) │  │
│  │  ← left 可拖放 →    ← center 可拖放 →         ← right 可拖放 →      │  │
│  └────────────────────────────────────────────────────────────────────┘  │
├──────────────────────────────────────────────────────────────────────────┤
│  收起条上的项目（拖动换位置 · 空格拿起后用方向键 · 右键有菜单）              │
│  ┌─ 在收起条上 ────────────────────────────────────────────────────────┐ │
│  │  ┌─ 左侧 ─────────┐  ┌─ 中间（已解锁）────┐  ┌─ 右侧 ─────────────┐ │ │
│  │  │ [浮屿水母]      │  │ [时钟] [中心图案]  │  │ [音乐] [用量环]    │ │ │
│  │  └────────────────┘  └───────────────────┘  └────────────────────┘ │ │
│  │  ┌─ 小面板（+N）──────────────────────────────────────────────────┐ │ │
│  │  │ [系统监控]                                                     │ │ │
│  │  └───────────────────────────────────────────────────────────────┘ │ │
│  └─────────────────────────────────────────────────────────────────────┘ │
│  ┌─ 可以放上去（拖进来即拿下）──────────────────────────────────────────┐ │
│  │  [电量] [外设电量] [计时器] [天气]                                  │ │
│  └─────────────────────────────────────────────────────────────────────┘ │
├──────────────────────────────────────────────────────────────────────────┤
│  中区与条形态规则（轻量单组，直接控制收起条核心排版）                        │
│  · 有摘要文字时，居中项目：[ 暂时隐藏 | 退到左侧 | 退到右侧 | 宽条共存 ]    │
│  · 摘要文字对齐：         [ 靠左 | 居中 ]                                │
│  · 收起条宽度模式：       [ 自适应 | 固定宽度 | 顶部长条 ]  (+ 滑块/档位)  │
│  · 显示右侧快速收起圆点： [ 开关 ]                                       │
├──────────────────────────────────────────────────────────────────────────┤
│  样式（标签页）：[ 时钟 · 中间 ] [ 中心图案 · 中间 ] [ 浮屿水母 · 左侧 ] … │
└──────────────────────────────────────────────────────────────────────────┘
```

### 7.2 交互细节逐项打通

1. **拖拽（`useLaneDrag.ts`）**：
   - 删除 `hit.lane === "center"` 的禁止拦截；`DropLane` 直接等于 `LaneId`（`"left" | "center" | "right" | "shelf" | "off"`）。
   - 在顶部预览条/镜像上拖动时，按三段区域（左翼 / 中区 / 右翼）命中落点，并在落点画竖线提示；当原中区为空时，预览条正中保留一块可识别的落点热区（约占中间 30% 宽度），拖到条正中即可落进 `center`。
2. **键盘与无障碍（`laneMoves.ts`、`CollapsedLanes.tsx`）**：
   - `BAR_LANES` 更新为 `["left", "center", "right", "shelf"]`，空格拿起后 `ArrowLeft` / `ArrowRight` 顺滑跨过「左侧 ↔ 中间 ↔ 右侧 ↔ 小面板」。
   - `ChipMenu.tsx` 的 `PLACES` 扩展为 `["left", "center", "right", "shelf"]`，右键一键「放在中间」。
   - 更新全部读屏文案与 `i18n/sections/settings/collapsedItems.ts`（删除 `denyCenter` 拒绝文案，把 `laneHint.center` 改为「居中显示，无摘要文字时排在正中」；刘海模式下仍显示「刘海右边最前」）。
3. **真实镜像（`barMirrorCapture.ts`、`BarMirror.tsx`）**：
   - `MirrorFrame` 扩展：识别 `.island__center-group` 内由 `data-bar-items` 标记的所有居中项，归入 `center` 可拖拽点击区；拖入 `center` 时实时计算插入竖线位置。
4. **设置入口对齐**：
   - 「外观 → 折叠尺寸」（`LayoutSettingsSection.tsx`）与「岛屿布局 → 收起条」里的宽度模式共用同一份 `IslandSettings`；在「外观 → 折叠尺寸」保留形态（贴顶 / 悬空药丸 / 刘海）、缩放、宽度模式、高度档位、边缘拖拽，避免用户按老习惯去「外观」找不到尺寸设置；在「岛屿布局 → 收起条」放最常用的宽度模式与中区规则，彻底终结三页来回切的问题。

---

## 8. 存储契约、同步白名单与兼容性清单

上线对应阶段时同步更新 `docs/architecture/contracts.md`、`docs/design/collapsed-bar.md` 与 `src/desktop/tauri/src/sync/settings_whitelist.json`：

| 存储位置 | 字段 / Key | 类型与默认值 | 备份 (`BACKUP_KEYS`) | 同步 (`settings_whitelist.json`) | 降级/兼容 |
|---|---|---|---|---|---|
| `fuyu-collapsed-items` | `items[].zone` | 扩展允许 `"center"`（保持 `version: 1`） | 已有 | 已有（`collapsedItems` 可选组） | 旧版过滤未知 `zone` 退回默认侧 |
| `fuyu-settings` | `collapsedCenterConflict` | `"hide" \| "left" \| "right" \| "coexist"`，默认 `"hide"` | 已有 | `sync` | 缺省按 `"hide"` |
| `fuyu-settings` | `collapsedTextAlign` | `"left" \| "center"`，默认 `"left"` | 已有 | `sync` | 缺省按 `"left"`；旧 `lyricsIslandCenter: true` 仍有效 |
| `fuyu-settings` | `collapsedShowQuietButton` | `boolean`，默认 `true` | 已有 | `sync` | 缺省按 `true` |
| `fuyu-settings` | `collapsedWidthMode` | `"auto" \| "fixed" \| "strip"`，默认 `"auto"` | 已有 | `sync` | 缺省按 `"auto"` |
| `fuyu-settings` | `collapsedFixedWidth` | `number`，默认 `480` | 已有 | `local`（跟屏幕分辨率走） | 缺省按 `480`，按当前屏钳位 |
| `fuyu-settings` | `collapsedStripPercent` | `number`（`50`–`100`），默认 `85` | 已有 | `local`（跟屏幕比例走） | 缺省按 `85` |
| `fuyu-settings` | `collapsedHeightPreset` | `"compact" \| "standard" \| "tall"`，默认 `"standard"` | 已有 | `sync` | 缺省按 `"standard"`（`38px`） |
| `fuyu-clock-prefs` | `{ format, showSeconds, dateMode, clickAction }` | 见 §6.2 | 新增入 `BACKUP_KEYS` | 新增入 `sync` | 缺省或坏字段回退默认值 |

---

## 9. 分期拆分与工程任务规划

按文件边界清晰切分，避免多任务撞车，每步皆可独立提交、验收、合入 `main`：

| 阶段 | 任务 | 核心内容 | 依赖 | 涉及编译 |
|---|---|---|---|---|
| **Phase 1a** | **T1：收起条真三区底层与渲染** | `CollapsedZone` 扩为三区、Grid 等翼居中布局、`contentNeed` 三区测宽、`usePillOverflow` 三区溢出优先级、刘海降级、`center-pattern` 纳入编排、`BarMirror` 采集支持 | — | 纯前端 |
| **Phase 1b** | **T2：中区让位策略、文字对齐与布局编辑器** | `collapsedCenterConflict`（`hide`/`left`/`right`）、`collapsedTextAlign`、`collapsedShowQuietButton`、`CollapsedLanes`/`useLaneDrag`/`ChipMenu`/`IslandBarPreview`/`BarMirror` 解锁中间车道、中英 i18n | T1 | 纯前端 |
| **Phase 2a** | **T3：宽度模式（固定宽 / 悬浮长条）、`coexist` 共存与高度档位** | `collapsedWidthMode` / `collapsedFixedWidth` / `collapsedStripPercent` / `collapsedHeightPreset`、边缘拖拽联动、满宽贴顶去反圆角、`coexist` 宽条共存、Rust `geometry.rs` 高度下限放宽 | T2 | 含 Rust |
| **Phase 2b** | **T4：本体内置轻量时钟 + `world-clock` 修复** | `system-widgets` 新增 `clock` 收起项 + `fuyu-clock-prefs` + 样式面板 + 等宽字体与整分省电计时；修复 `plugins/v3/official/world-clock` 本地时间条显 | T1（可与 T2/T3 并行） | 纯前端 + 官方插件 |
| **Phase 3** | **T5（可选）：插件协议 `defaultZone` 与设置收敛** | `packages/plugin-base` 与 `slots.ts` 为 `island.collapsed/v1` 增加可选 `defaultZone?: "left" \| "center" \| "right"`；整理「岛屿布局」与「岛上显示」交叉入口 | T2 | 前端 + SDK |

### 各任务关键 `--scope` 文件边界

- **T1**：`src/desktop/ui/lib/settings/collapsedItems.ts`、`src/desktop/ui/windows/island/IslandCollapsedBar.tsx` / `.css`、`src/desktop/ui/windows/island/collapsedContent.ts`、`src/desktop/ui/windows/island/useCollapsedContent.ts`、`src/desktop/ui/windows/island/usePillOverflow.ts`、`src/desktop/ui/windows/island/collapsedOverflow.ts`、`src/desktop/ui/features/plugin-kernel/barMirrorCapture.ts`、`src/desktop/ui/features/center-pattern/`（接入编排）、对应 `tests/unit/island/` 与 `tests/regression/island/collapsed-slots.*`。
- **T2**：`src/desktop/ui/lib/settings/types.ts`、`settingsDefaults.ts`、`normalizeLayoutSettings.ts`、`src/desktop/tauri/src/sync/settings_whitelist.json`、`src/desktop/ui/windows/island/IslandCollapsedBar.tsx` / `.css`、`IslandSummary.css`、`src/desktop/ui/windows/settings/island-layout/`（`IslandLayoutPage`、`CollapsedLanes`、`useLaneDrag`、`laneMoves`、`ChipMenu`、`IslandBarPreview`、`BarMirror`、`itemPlace`、`centerItems`）、`src/desktop/ui/i18n/sections/settings/collapsedItems.ts` / `layout.ts`、对应单测与回归页。
- **T3**：`src/desktop/ui/windows/island/layout.ts`、`collapsedWidth.ts`、`useCollapsedWidth.ts`、`IslandApp.tsx`、`IslandShell.css`、`IslandTopEdge.css`、`src/desktop/ui/windows/island/resize/useIslandResize.ts` / `detents.ts`、`src/desktop/ui/windows/settings/sections/LayoutSettingsSection.tsx`、`src/desktop/tauri/src/island/geometry.rs` / `mod.rs` / `tests.rs`、对应单测与 `tests/regression/island/island-resize.*`。
- **T4**：`src/desktop/ui/features/system-widgets/`（新增 `clockPrefs.ts`、`useClockPrefs.ts`、`ClockChip.tsx` / `.css`，并在 `plugin/island.tsx` & `plugin/settings.tsx` 注册）、`src/desktop/ui/windows/settings/island-layout/useCollapsedLayout.ts`、`IslandBarPreview.tsx`、`src/desktop/ui/lib/settings-backup/backup.ts`、`plugins/v3/official/world-clock/src/island.tsx`。

---

## 10. 测试策略与真机实测清单

### 10.1 自动化测试覆盖

- **单元测试（`tests/unit/`）**：
  - `collapsed-items.test.mjs`：`zone: "center"` 的读写、排序、跨区移动、兼容旧数据与非法值过滤。
  - `lane-moves.test.mjs`：键盘四车道流转（`left ↔ center ↔ right ↔ shelf`）、`placeItem` 插入排序、撤回恢复。
  - `collapsed-bare-width.test.mjs`：纯中区紧凑宽度、左宽右窄对称测宽、`fixed` / `strip` 宽度与屏宽钳位。
  - `collapsed-overflow.test.mjs`：三区溢出折入优先级（先翼后中）。
  - 新增 `clock-prefs.test.mjs`：时间/日期格式化、12h/24h、下一次整分对齐延迟计算。
  - Rust 单测（`src/desktop/tauri/src/island/tests.rs`）：紧凑高度 `30px` 下 `grown_collapsed_height`、`stage_width_for` 与窗口矩形计算。
- **回归页（`tests/regression/`）**：
  - `island/collapsed-slots`：新增纯中区、三区平衡、有摘要文字下 `hide` / `left` / `right` / `coexist`、摘要居中、隐藏收起圆点、长条形态截图与断言。
  - `settings/settings-collapsed-lanes` & `settings/settings-island-layout`：拖入中间车道、右键「放在中间」、`BarMirror` 中区命中区。
  - `island/island-resize`：`fixed` 与 `strip` 模式拖拽边缘交互。

### 10.2 真机实测清单（Windows & macOS）

1. **绝对居中与对称性**：关掉左侧水母与右侧收起圆点，仅在中间放内置时钟，确认岛屿紧凑居中且时钟视觉居中；左侧加 1 项、右侧加 3 项时，确认中区依然严格居中、不与左右重叠。
2. **任务让位流转**：开启进行中待办 / 播放带歌词音乐 / 触发 Agent 运行，分别切 `暂时隐藏 / 退到左侧 / 退到右侧 / 宽条共存`，确认切入切出平滑无闪烁，收到新消息预览时仍能完整读完消息。
3. **悬浮长条与贴顶通栏**：`pill` + `strip(85%)` + `compact(30px)` 浮在屏幕上方时，点击空白处展开成面板、收起后平顺回到长条；Windows 150% DPI 与 macOS Retina 下边缘无发虚、点击穿透区域准确；`top` + `strip(100%)` 贴顶满宽时反圆角耳朵正确消失。
4. **多显示器与刘海/任务栏退回**：将长条拖到更窄的副屏，确认自动按副屏钳位不出屏；MacBook 刘海屏上确认中区项目自动排在刘海右翼最前、不被摄像头挡住；Win11 吸附任务栏时宽度模式自动回退不越界。
5. **内置时钟省电与稳定性**：不开秒时观察 WebView 仅每整分钟刷新一次；开启秒后等宽数字无左右抖动；休眠唤醒后时间立即校准。
