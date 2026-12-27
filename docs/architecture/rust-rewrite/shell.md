---
status: active
last_reviewed: 2026-12-23
---

# Rust 重写的行为清单：岛、窗口、外观和设置

重写后的程序按这份清单验收。写的是今天的浮屿实际怎么做，不写怎么重写。

- 以代码为准，对应提交 `b49c50feb`，之后到 `b2ed0c930` 的修复逐笔补过。和现有文档对不上的地方列在最后。
- 只读了代码、提交和测试，没有运行程序。**没核实**的地方都写明。
- 「必须保住的规则」每条后面是修它的提交。
- 收起条上的各个项目（音乐、待办、Agent、消息）自己的行为不在这里，见同目录的其他清单。

目录：[设置怎么存](#0-设置怎么存各节共用) · [岛：开合](#1-岛本身开合焦点层级) · [岛：尺寸和收起条](#1b-岛本身尺寸页面收起条) · [窗口](#2-窗口) · [外观主题](#3-外观主题) · [贴边](#4-贴边和全屏) · [托盘](#5-托盘--菜单栏图标) · [设置窗口](#6-设置窗口) · [首次引导](#7-首次引导) · [侧边翼](#8-侧边翼) · [多屏和缩放](#9-多屏缩放和位置) · [动效](#10-动效) · [无障碍](#11-无障碍) · [多语言](#12-多语言) · [和文档对不上的](#13-和文档对不上的) · [没核实的](#14-没核实的)

## 0. 设置怎么存（各节共用）

| 项 | 今天的做法 |
|---|---|
| 主存储 | 页面 `localStorage` 的 `fuyu-settings`，一个 JSON 对象，所有岛的设置都在里面 |
| 镜像文件 | 数据目录的 `settings.json`：`{ app: "fuyu", version: 1, keys: { "fuyu-*": 字符串 } }`，可带顶层 `newerValues`、`newerTuckChoices`（给退回旧版再升级时补设置用） |
| 读坏了 | JSON 坏了用默认值；单个字段越界就夹回范围，不认识的值换成缺省，不报错 |
| 改了通知谁 | 本窗口事件 `fuyu-settings-updated`，别的窗口靠 `storage` 事件，后台靠宿主事件 `settings.changed` |
| 跨设备同步 | 按 `crates/fuyu-kernel/src/sync/settings_whitelist.json` 逐字段：`sync` 同步、`local` 只存本机、`firstMergeOnly` 只在第一次合并时带、`optional` 用户勾了才同步、`byId` 按条目的 id 逐条合并（`fuyu-setting-presets`、`todoProjects`、`fuyu-market-plugins`、`fuyu-actions`、`fuyu-plugin-storage`） |
| 新装的判断 | 没有 `fuyu-settings` 就是新装 |
| 写数据文件 | 先写临时文件再改名替换；被别的程序占着时等 50、100、150ms 各再试一次 |

下面各表没写「存在哪」的，都在 `fuyu-settings`。「同步」一列：✓ 同步，本机 = 只存本机。

**新装和老用户的缺省值不一样**（老设置里缺这个字段时用右边的值，不能统一成一套）：

| 键 | 新装 | 老设置缺字段 |
|---|---|---|
| `expandTrigger` | `hover` | `click` |
| `hoverExpandDelayMs` / `hoverCollapseDelayMs` | 0 / 0 | 300 / 400 |
| `panelWidth` / `maxPanelHeight` | 800 / 320 | 560 / 490 |
| `islandCornerRadius` | 24 | 30 |
| `islandBackgroundColor`、`darkBackgroundColor` | `#030303` | `#000000` |
| `pulseBrightness` | 160 | 100 |
| `autoTuckSeconds` | 120 | 30 |
| `minimizeAction` | `tuck` | `tray` |
| `messageNotice` | `banner` | `line` |
| `collapseMode` | `leave` | 展开方式是 `hover` 或 `clickCollapseOnLeave` 开着是 `leave`，否则 `outside` |
| `expandStartPage` | `last` | 看旧的 `rememberLastPage`：开 = `last`，关 = `home`，也没有就 `last` |
| `translationTarget` | `island` | `window` |
| `carryOverIncompleteTodos` | 关 | 开 |
| `shelfRemoveMissing` / `shelfRemoveAfterDragOut` / `shelfShowCount` | 都开 | 都关 |
| `agentAlertStarted` / `agentAlertSeconds` / `agentRemindSeconds` | `off` / 8 / 0 | `everyTurn` / 5 / 60 |

还有几条读旧值的规则：

- `uiSkin` 是 `onyx` 又没存过 `panelFade` 的，按渐隐开、着色 `custom`。
- `collapsedScale` / `expandedScale` 正好是 0.81 / 0.88 时，读成 0.82 / 1.05；这两个键没有时用旧的 `sizeScale`。
- 没有 `marginY` 时用旧的 `margin`；`topEdgeLayoutVersion` 缺或小于 1、顶部距离又是 31 或 12 时，读成 0。
- `menuBarPlacement` 的旧值 `over` 当 `notch`；Windows 上存的是 `notch` 而 `topEdgeLayoutVersion` 小于 2 或没有时，读成 `below`。

一次性迁移，做过就记标记，之后用户手选旧值不再被改。新装时前四个标记直接记上，不迁移；网页存储是空的、`settings.json` 里已经有 `fuyu-settings` 时（装过普通版再第一次开商店版，或网页存储被清掉），五个标记都在放入设置之前记上，也不迁移（0.4.2-beta.2 起）：

| 标记键 | 做什么 |
|---|---|
| `fuyu-glass-backdrop-default-v1` | `glassBackdrop` 从 `wallpaper` 改 `native` |
| `fuyu-panel-fade-floor-default-v1` | `panelFadeFloor` 从 86 改 100 |
| `fuyu-agent-light-jellyfish-v1` | `agentLightStyle` 从 `dot` 改 `mark` |
| `fuyu-collapsed-text-default-v1` | `showCollapsedText` 改成开 |
| `fuyu-collapsed-text-flash-v1` | `fuyu-collapsed-text` 里 Agent 和会议的去处从 `panel` 改 `flash` |

必须保住的规则：

- `settings.json` 读不出来时不能把它当空的，不清掉已有设置。`c077faa7e`
- 退回旧版再升级，旧版不认识而丢掉的设置要补回来。`a18d2ec03` `0f99438bd` `e840c3607`
- 补回来的设置，不能被页面自己填的默认值（比如空名单）清掉；等有窗口读到最新的 `settings.json`、确认还在，才提醒用户。没留住的下次启动再补。`3e644e758`
- 另一台电脑恢复默认的设置，这台当时没开窗口，之后开窗口也不能用旧值写回去。`808c66be0`
- 本机正在改的岛尺寸，不被同步来的旧值盖掉。`de961a198`

可直接搬的测试：`tests/unit/settings/` 的 `settings-file`、`settings-backup`、`settings-changed`、`renamed-keys`、`legacy-switches`、`sync-settings-whitelist`、`sync-settings`、`panel-fade-floor-migration`（都是 `.test.mjs`）；`tests/unit/island/glass-backdrop-migration.test.mjs`；`crates/fuyu-kernel/src/settings_file/tests.rs`、`newer_values_tests.rs`、`sync/settings_meta_tests.rs`。

## 1. 岛本身：开合、焦点、层级

**做什么**：屏幕边上常驻的一条小岛，点或悬停展开成面板，移开或点外面收起。
**从哪进**：启动就在；托盘「显示岛屿」；再次打开浮屿；全局快捷键；通知和别的窗口的「在岛上打开」。总开关在设置 → 通用「桌面上显示什么」。

### 设置项

| 键 | 默认（新装） | 范围 | 同步 |
|---|---|---|---|
| 岛的总开关 | 开 | 数据目录 `desktop-forms.json` 的 `{ "island": bool }`，读坏按开 | 本机，不进备份和重置 |
| `expandTrigger` | `hover` | `click` / `hover` / `preview` | ✓ |
| `hoverExpandDelayMs` / `hoverCollapseDelayMs` | 0 / 0 | 0–1000 / 0–2000 | ✓ |
| `collapseMode` | `leave` | `leave` 移开收 / `outside` 点外面收 / `manual` 手动 | ✓ |
| `pageCollapseModes` | `{}` | 每页单独一种，最多 64 页 | ✓ |
| `clickCollapseOnLeave` | 关 | 开关 | ✓ |
| `previewAutoExpandMs` | 0 | 0 / 1000 / 1500 / 2500 | ✓ |
| `previewSources` | agent、music、meeting、todo、unread、timer | 另有 `clock` | ✓ |
| `previewEmptyAction` / `previewLayout` | `summary` / `single` | `summary` `clock` `hide` / `single` `dual` | ✓ |
| `previewRotate` / `previewChipContext` | 开 / 开 | 开关 | ✓ |
| `hoverTakesKeyboard` | 关 | 开关 | 本机 |
| `islandExpandShortcut` / `islandLayerShortcut` | 空 / 空 | 后者要 `islandLayerShortcutChosen` 为真才有效 | 本机 |
| `revealOnMessage` | 开 | 开关 | ✓ |
| `messageNotice` / `messagePanelSeconds` | `banner` / 8 | `line` `banner` `panel` / 3 5 8 15 30 | ✓ |
| `messageBarContent` | `auto` | `auto` `full` `icon` | ✓ |
| `idleDim` / `idleDimSeconds` / `idleDimOpacity` | 关 / 30 / 35 | 秒 1–3600，% 5–90 | ✓ |
| `hoverHaptic` / `hoverHapticStrength`（只在 Mac 显示） | 关 / `light` | 开关 / `light` `medium` `strong`；0.6 秒内不重复震 | ✓ |
| `powerMode` | `smart` | `normal` / `smart` / `saver` | 本机 |
| 小贴士 | 开 | 键 `fuyu-first-hints`：`{ dismissed, shown, lastShownAt, opens, off }` | 不在同步名单里 |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 收起条置顶、不进任务栏；岛以外的透明区域点击直接落到下面的窗口 |
| 悬停 | `hover` 停满延迟展开；`preview` 先长出预览层，高是收起条高度（至少 38）加 52，标准高度时 90px，宽至少 400（双栏 468），每 4 秒轮换；停在消息、邮件、音乐按钮上不展开 |
| 展开 | 同一时间只看一页；上次那页、首页、固定页或活动页开头 |
| 没内容 | 没装插件、没有组件时显示空岛的打招呼和引导入口；插件宿主出错时改显示宿主错误，不当成空岛 |
| 闲置变淡 | 只在收起、没贴边、没消息、没菜单、没在拖时变淡，变淡后点击穿透；鼠标靠近就恢复 |
| 断网 | 岛本身不依赖网络 |
| 岛关掉 | 窗口销毁，后台照常跑；托盘图标强制显示。被叫出来时临时建岛，收起 10 秒后关，从没展开过的 60 秒后关 |
| 岛关着时再次打开浮屿 | 不显示岛，打开设置的通用页 |
| 小贴士 | 收起条上偶尔说一句用法，8 秒后消失，鼠标停在上面不消失也不展开岛。共 7 条，第一次用到 Agent、消息、贴边时各一条，展开满 5、12、25、40 次各一条；同一天最多一条，后四条和上一条至少隔 3 天，每条最多 2 或 3 次；勿扰、贴边、引导演示时不出 |
| 页面还没准备好 | 发给岛的入口请求在 Rust 里排队，最多 16 条、30 秒 |

### Windows 和 Mac 不一样

| 项 | Windows | Mac |
|---|---|---|
| 窗口 | 普通置顶窗口，丢了置顶自己补 | 非激活的 NSPanel，点它不激活浮屿 |
| 形态 `islandForm` 默认 | `top` | `auto`：有真刘海用刘海，没有就贴顶 |
| 顶边 `menuBarPlacement` 默认 | `below` | `notch`（压在菜单栏上） |
| 点岛外收起自动弹出的卡片 | 有 | 命令是空的，不会提前收 |
| 收进任务栏 | 只有 Windows 11 | 没有 |
| 触感反馈 `hoverHaptic` | 不显示 | 有，默认关 |

### 必须保住的规则

点击和焦点：
- 岛启动、显示、弹消息都不抢键盘焦点，显示后也不会又消失。`1e1f1c4dd` `3d923738a` `1c179ebc5`
- 悬停刚展开 0.5 秒内，点空白的那一下不收起；这次保护只用一次，先按了别处也算用掉。`f77274b1d` `3b47c601d`
- 快速连点每一下都切换。`94fa319d0`
- 页头任意空白处能收起；点插件页里面不收岛。`09aa28921` `603152dcd`
- 有菜单开着时，点空白先只关菜单；岛收起时所有菜单和弹层一起关。`a0bc1eddb` `825526fd3` `7a4db8ec3`
- 悬停借焦点不合成 Alt 键、等 160ms、鼠标按着时不换。`efee107ab`
- 还焦点时任务栏不闪，跳过最小化的窗口；快捷键打开拿到的焦点不被悬停逻辑还掉。`eb8a308ea` `9bfbd310a`

悬停和收起：
- 延时为 0 也要先看指针是不是停在提示或通知按钮上。`1d5367a3e`
- 读不到鼠标坐标按「不在岛上」，不误展开也不卡住。`b2ff1a420`
- 面板变窄而鼠标没动，不算移出。`68ee619c5`
- 「点外面收」模式下，悬停打开的仍然移开就收。`97c8d5de5`
- 在面板里点过之后移开照样收。`c1a758f2c`
- 快速拖边改面板大小，松手时鼠标在外也不收。`faa8f592f`
- 正在编辑、翻译有内容、设成只点按钮才收时，闲置不收。`a9031940d`
- 滑动过程中保持悬停状态；隐藏时补发一次离开。`acce903a8`
- 收起条正显示消息预览时，悬停不展开；插件消息自己带操作按钮的除外。`802a4f154`
- 鼠标停在小贴士的正文上，不展开岛、小贴士也不消失；英文不截断。`66083c02c`
- 把文件拖到收起的岛上，放下或移开后，拖放提示都要消失。`6a52ee730`
- Windows 上收起动画结束后约 50 毫秒，整个岛窗口（不只是岛那一块）重新合成一次，擦掉右边和下边可能留下的旧像素；看不出闪，不拖慢收起，连续开合只在最后一次收起后做，闲着时不做。C343
- 自动弹出的面板只在悬停时留着，最多 30 秒。`cd775bc84`
- 点自动弹出的卡片旁边算点外面；任务栏上方的面板算在岛里。`a3a2f0490` `3f1853cf3`

层级：
- 层级快捷键默认不设（带默认值时和编辑器冲突）；退到后面前先说一声，托盘能叫回。`9a6832153`
- 退到下层后再按一次要真的回到最前。`d034408c0`，Mac `389f61324`
- 置顶丢了自动补，60 秒最多 5 次，不和别的程序无限抢。`203d09c9a` `667f975b0`
- 有第三方顶栏时，岛能贴最顶、保持在上、不被往下推。`f9d1b35a8` `780ccf43a` `b41fc6864`

入口：
- 岛关着时，「在岛上打开」和托盘都能把它叫出来；临时叫出的用完自己关。`d3480e73e` `0c459864a` `82a63168d`
- 隐藏状态下第一次布局不能等动画帧。`d4b918041`
- 岛看不见的原因写进 `island-visibility.log`，只记窗口类名，不记标题和路径。`df836000a` `cf6f4462f`

### 数据和接口

- 文件：`desktop-forms.json`、`island-zorder.log`、`island-visibility.log`（日志超 64 KB 删前一半）。
- 命令：`set_island_layout`、`set_island_interaction`、`show_ready_island`、`minimize_island`、`take_island_hover_focus`、`take_island_click_focus`、`release_island_hover_focus`、`island_is_foreground`、`start_island_resize`、`set_island_banner_rect`、`set_island_overflow_rect`、`set_island_side_bubble_rect`、`set_island_outside_click_watch`、`set_island_cursor_tracking`、`set_island_file_drop_accepted`、`get_island_layer`、`toggle_island_layer`、`open_island_entry`、`take_island_entries`、`get_desktop_forms`、`set_island_enabled`。
- 事件：`island-hover-changed`、`island-hold-changed`、`island-resize`、`island-banner-hover-changed`、`island-outside-click`、`island-dim-wake`、`island-cursor-moved`、`island-layer-changed`、`island-expand-shortcut`、`island-reveal-requested`、`desktop-forms-changed`。
- 别的程序：再次启动浮屿会把参数交给已开着的那个；没有参数时：岛开着就显示岛，图标藏着的话再打开设置的通用页；岛关着只打开设置的通用页。`fuyu://` 链接走同一条路。岛关着时，要岛页面回答的本地接口请求回 503。
- 环境变量 `FUYU_START_WITHOUT_ISLAND=1` 启动时不建岛。

### 能直接搬的测试

- `tests/unit/island/`：`hover-open-click`、`hover-focus`、`hover-preview`、`hover-action-zone`、`blank-click`、`idle-dim`、`empty-island`、`island-entry`（`.test.mjs`）。
- `src/desktop/tauri/src/island/`：`tests.rs`、`topmost_guard_tests.rs`，以及 `entry.rs`、`lifecycle.rs`、`hover_linger.rs`、`hover_report.rs`、`edge_hover.rs`（测试在 `edge_hover_tests.rs`）、`position_guard.rs`、`notch.rs`、`resize.rs`、`outside_click.rs`、`layer.rs` 里的内联测试。

## 1b. 岛本身：尺寸、页面、收起条

**做什么**：收起条和面板多大、有哪些页、条上放什么、放不下怎么办。
**从哪进**：设置 → 岛屿布局的「排列」「位置与尺寸」；岛的右键菜单「调整大小」；直接拖边。

### 设置项

| 键 | 默认 | 范围 | 同步 |
|---|---|---|---|
| `collapsedScale` / `expandedScale` | 1 / 1 | 0.75–1.4 | 本机 |
| `panelWidth` / `maxPanelHeight` | 800 / 320 | 480–7680 / 320–4320，实际再按屏幕工作区夹 | 本机 |
| `sharePageSize` / `pageSizes` | 关 / `{}` | 每页各记一份，最多 64 页，高至少 240 | 本机 |
| `collapsedWidthMode` | `auto` | `auto` / `fixed` / `strip` | ✓ |
| `collapsedWidthExtra` / `collapsedFixedWidth` / `collapsedStripPercent` | 0 / 480 / 85 | −60–7340 / 220–7680 / 50–100 | 本机 |
| `collapsedHeightPreset` | `standard` 38px | `compact` 30、`tall` 44 | ✓ |
| `collapsedEdgeResize` / `collapsedResizeBadge` | `alt` / 开 | `alt` `hold` `hover` `off` | ✓ |
| `notchWingMax` / `notchWingAlign` | 100 / `in` | 100–3720 / `in` `out` `center` | 本机 / ✓ |
| `showTitle` / `showCollapsedText` / `collapsedOverflowMore` | 关 / 开 / 开 | 开关 | ✓ |
| `collapsedShowQuietButton` / `fuyuTabIcon` | 开 / 关 | 开关 | ✓ |
| `collapsedCenterConflict` / `collapsedTextAlign` | `coexist` / `left` | `hide` `left` `right` `coexist` / `left` `center` | ✓ |
| `expandStartPage` + `expandStartPageId` | `last` | `home` / `last` / `fixed` / `active` | ✓ |
| `hoverSwitchPage` + `hoverSwitchDelayMs` | 关，0 | 0–1000 | ✓ |
| `wheelSwitchPage` / `panelWheelSwitchModifiers` | 关 / `off` | 后者 `off` `Alt` `Ctrl` `Shift` | ✓ |
| `pageArrows` / `pageArrowKeys` / `pageSwipe` | 都开 | 开关 | ✓ |
| `pageDigitModifiers` | `Alt` | 只收 Ctrl、Alt、Shift | 本机 |
| `pageNextShortcut` / `pagePreviousShortcut` | `Ctrl+Tab` / `Ctrl+Shift+Tab` | 不收 Alt+Tab、Win+Tab 及带 Shift 的 | 本机 |
| 收起条的双击、中键、滚轮上、滚轮下 | 都是 `none` | 键 `fuyu-collapsed-gestures`：`{ doubleClick, middleClick, wheelUp, wheelDown }`；值 `none` `toggle-expand` `media-play-pause` `media-previous` `media-next` `open-search` `screenshot` `volume-up` `volume-down`，或 `command:<插件>:<命令>` | 不在同步名单里 |

另有自己的键：`fuyu-island-pages`（页序、隐藏、图标、名字 ≤16 字、放左右侧）、`fuyu-collapsed-items`、`fuyu-collapsed-text`、`fuyu-page-icons`、`fuyu-custom-panels`（这五个和 `fuyu-side-docks` 同属可选同步组 `collapsedItems`）、`fuyu-last-page`。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 宽都是 `panelWidth`；高是 `maxPanelHeight`，下面几页各有自己的默认高（`maxPanelHeight` 是 320 时）：Agent（`agents`）427、`clipboard` 508、`todo` 381、`calendar` 395、`@fuyu/github-issues` 412、`@fuyu/system-monitor` 410、`@fuyu/stock` 382，`maxPanelHeight` 改多少它们就跟着加减多少，夹在 240–4320。内容多了在页里滚；单独拖过的页记自己的尺寸；`sharePageSize` 开着时所有页（内置页和插件页，单独调过的也算）都用首页的尺寸，侧边高度选「同面板」时也用它 |
| 收起条放不下 | 收进「+N」小面板；关掉 `collapsedOverflowMore` 就直接不显示 |
| 条上没内容 | 默认只有状态灯；没内容的项目不占位 |
| 插件休眠 | 先显示加载中，好了再换上 |
| 拖边改宽 | 默认要按住 Alt（Mac 是 ⌥）才出提示线 |
| 贴边 | 条上不带内容 |

Mac 不一样：有刘海时条分成左右两翼，歌词、待办默认收进「+N」，Agent 和会议的变化在刘海下面滑出 4 秒。

### 必须保住的规则

页面：
- 悬停切页不来回跳：要停 120ms，展开过程中不切。`e7980ec4a` `855c238d9` `ab0bc74c8` `782107664`
- 快捷键、滚轮、设置预览的页序和页头从左到右一致。`9413366e4` `d09b7914f` `abbcbd806` `38813b37d`
- 新装第一次展开落在首页。`a91b15916`
- 触控板惯性滑过之后还能再滑。`b8ee58c6a`
- 「面板宽度」对首页也生效，不会停在 6 列宽。现在列数和行数按面板大小算，组件整体缩放 0.85–1.2 倍。面板矮到按 0.85 倍也放不下时不再往小缩，列数铺满宽度，组件区上下滚。面板一下子变窄时，卡片不能整页消失。`d8682ac45`
- 改大小的拉环上面盖着透明层也要能拖，光标跟着变。`a9ee57154`
- 展开面板里的悬停卡片留在面板内，靠近底边就翻到上面；卡片不被鼠标箭头盖住。`d617be840` `7ee03cfb0`

收起条：
- 溢出时已有的项目不重挂，宽度不先缩后扩；放大缩放时不误收进「+N」。`80d58ed6f` `7dec72f68`
- 居中项和歌词并存，放不下挪到右边；通知盖住时设置里不能看着像被重置。`07318add9`
- 中心图案对准岛的中线，被挤到时让开。`c8c979205` `b56429438` `be1d1c537`
- 同一条内容不重放淡入和光边。`c85283af8` `9b0a461c5`
- 刘海翼跳过放不下的项目，并借用另一边。`cb3ed2414`
- 收起的岛不弹名称提示；图标提示等 0.4 秒。`95584e6ef` `7bc4c94a1` `c87270ec9`
- 刘海下滑出的文字停 4 秒；0 个待办不显示。`7fdcc0516` `d5a32f914`
- 状态灯和「+N」并排，不互相盖。`f41b643de`
- 休眠的插件先显示加载中再换。`e3b776202`
- 有空的插件项目或固定收进「+N」的项目时，量宽度不能反复切换，否则岛会崩。`9cbe21cbb`
- 滚轮设成调音量时，每次加减 5%；滚轮动作 220ms 内只算一次。`9c2d7a0e1`

测试：`tests/unit/island/` 的 `page-hover-gate`、`wheel-page-switch`、`page-arrows`、`panel-paging`、`page-size`、`island-pages-layout`、`collapsed-items`、`collapsed-fit`、`collapsed-overflow`、`collapsed-center`、`collapsed-bare-width`、`collapsed-gestures`、`center-pattern`、`header-tab-fit`、`notch-text`、`notch-wing-width`、`notch-header-overflow`、`island-resize`。

## 2. 窗口

**做什么**：每种界面是一个独立窗口，用 label 区分，网页用 `?window=` 决定画什么。
**从哪进**：大多按需创建，不是启动就建。

| label | 尺寸（逻辑像素） | 说明 |
|---|---|---|
| `main` | 至少 820×460 | 岛的透明舞台，宽度跟着最宽的页走，不可调 |
| `settings` | 980×720，最小 680×420 | 普通窗口，无系统标题栏 |
| `onboarding` | 铺满岛所在的屏 | 透明遮罩，只有卡片接鼠标 |
| `translation` | 480×640，最小 480×380 | 置顶，可调 |
| `clipboard` / `clipboard-preview` | 380×559 / 420×559 | 置顶，不进任务栏；预览窗口不拿焦点 |
| `tray-menu` | 320×420，随内容变 | 托盘卡片，也用来显示岛的右键菜单 |
| `drag-grid` | 铺满工作区 | 拖岛时的中线，鼠标穿透 |
| `taskbar-lyrics` | 280×48 | 只在 Windows 11 |
| `side-left` / `side-right` | 随内容 | 侧边翼 |
| `desktop-widgets(-<n>)`、`screenshot-<n>`、`pin-<n>`、`plugin-window-<n>`、`plugin-try-<n>` | — | 别的清单管 |

设置项：没有单独的设置。兼容渲染（Windows）从托盘原生菜单或自动恢复进入。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 关窗口 | 剪贴板、翻译、预览先藏起来，一直没再开就销毁：翻译 3 分钟，剪贴板 3 分钟（开着「预热窗口」就一直留着，Windows 默认开，Mac 默认关），预览 2 分钟（剪贴板窗口关了的话 5 秒）；设置和引导真的关掉 |
| 最后一个窗口关了 | 程序不退出，只有明确的退出才退出 |
| 网页崩了 | 自动重载，60 秒内最多 3 次；显卡进程反复崩就切到兼容渲染并重启 |
| 所有窗口共用的 WebView2 主进程没了（Windows） | 重载救不回来，整个浮屿重启一次；启动不满 60 秒、已经在重启、正在退出或关机时不重启，免得一直重启 |
| 启动 | 岛的第一帧出来后，再跑不急的初始化；等不到最多 1.5 秒就开始 |

### Windows 和 Mac 不一样

- Mac 上岛、托盘卡片、侧边翼是 NSPanel；平时不在 Dock 里，设置窗口开着时才有 Dock 图标。
- Mac 上剪贴板和翻译窗口能盖在别的全屏 App 上，打开时不激活浮屿。`eba5ea044` `1c778dbd2`
- `main` 收到关闭请求（比如 Alt+F4）：Windows 退出整个程序，Mac 忽略。
- Windows 才有兼容渲染和「不跟系统文本大小」的处理。

### 必须保住的规则

- 界面不跟 Windows 的「文本大小」放大，文字不虚。`6d516f464` `681ddad50`
- 网页卡在隐藏状态变成白屏的，窗口再显示时要自己恢复；崩溃页点重载要有反馈。`3523cc5fd` `677e7ad4a`
- 关掉兼容渲染再重启，要真的回到硬件渲染。`46a37a448`
- 系统缺新版公共控件库也能启动。`74fb5efdd`
- 启动途中就收到的命令，要能按需初始化，不能报错。`519188d7c`
- 文案分区没加载完时，岛不能崩。`46408c1d3` `86d6cc411` `564aae57a` `ee6b486b4`
- 钥匙串弹框不卡住主线程。`07cec2aad`
- Mac 上后台线程不碰 AppKit。`ca1f87724` `7f4473e2b` `01adf02d3`
- Mac 上关掉岛或侧边翼不能崩。`c56ed800c`
- 窗口里不能选中普通文字，没有拼写检查，第一下点击就有效。`d2e9cb7fa` `33493f750`
- WebView2 主进程没了，岛、设置、托盘卡片会一起变空白，用户只能去任务管理器结束，所以要自己重启；`webview-crashes.log` 里记 `restarted`，没重启的记 `gave-up`。`92361ebfb`
- 拿着锁的时候不许等主线程（问窗口句柄或位置、建窗口、改托盘菜单都算等）：主线程可能正等同一把锁，两边互等，所有窗口一起卡死。先问好再上锁，或放开锁再问。改过的有托盘、贴图、录屏、任务栏占位、Mac 的剪贴板窗口。`1c01c1fd2` `93cccc475` `052247856` `4162762ea` `a01a97186`
- 常驻缓存要有上限。`5af04345e`
- Mac 上不漏应用图标、系统对象和媒体助手进程；识字放在用完就退的子进程里。`bf74e330b` `fcf9cd06b`
- 开机自启：任务管理器里禁用了要说出来；程序换位置后自动改路径；自启时推迟 5 分钟再查更新。`e8ea7a78f`
- 路径超过 260 字符时说明原因，不写坏注册表。`467af1cdd`
- 重装或取消安装都保留自启；`bin\fuyu.exe` 被占用不中止更新。`f7a64c8e1` `398da62df` `57b584761` `058cd062e` `daca50f4f`

### 数据和接口

- 文件：`webview-crashes.log`、`frontend-errors.log`；设了 `FUYU_WINDOW_TRACE=1` 才写 `window-open-trace.log`。
- 注册表：开机自启值 `HKCU\…\Run` 的 `Fuyu`，内容是 `"<exe>" --autostart`；链接协议 `HKCU\Software\Classes\fuyu`。
- label 和 `?window=` 的值是对外契约，权限文件按 label 写。

测试：`tests/unit/island/window-services-map.test.mjs`、`window-services-layers.test.mjs`、`island-window.test.mjs`；`tests/unit/system/startup-trace.test.mjs`、`crash-report.test.mjs`、`frontend-resilience.test.mjs`。

## 3. 外观主题

**做什么**：改岛的颜色、字体、玻璃、渐隐、刘海边框，存成预设，导入导出主题文件。
**从哪进**：设置 → 岛屿布局的「主题」标签（页 `theme`、`themeStyle`）。

### 设置项（除写明的都同步）

| 键 | 默认 | 范围 |
|---|---|---|
| `appearanceMode` / `uiSkin` | `classic` / `default` | `classic` `liquidGlass` / `default` `onyx` |
| `themeMode` | `dark` | `dark` `light` `system` |
| 深色一套 `dark{Background,Text,Pulse,Ink}Color` | `#030303` `#ffffff` `#3ae489` 空 | 颜色；`Ink` 空 = 自动选黑白 |
| 浅色一套 `light…` | `#f2f2f5` `#1c1c1f` `#1f9d55` 空 | 同上 |
| `collapsedDark` / `panelDark` / `windowsDark` | 都关 | 浅色时哪些部分仍用深色；`windowsDark` 本机 |
| `accentMode` / `accentColor` | `default` / `#74d6ff` | `default` `windows` `pick` |
| `pulseBrightness` | 160 | 50–160 |
| `fontFamily` / `fontScale` | `system` / 100 | `system` `pixel` `rounded` `serif` `mono` `custom` `installed` / 85–125 |
| `customFontId` / `installedFontName` | 空 | 本机 |
| `opacity` / `islandOpacity` | 100 / 100 | 50–100 / 20–100 |
| `islandCornerRadius` / `topFilletRadius` / `islandCornerShape` | 24 / 8 / `squircle` | 16–40 / 0–12 / `squircle` `round` |
| `glassIntensity` / `glassColorStrength` | 25 / 30 | 0–100 |
| `glassStyle` / `glassColorSource` | `flow` / `accent` | `static` `flow` `aurora` `shader` / `accent` `cover` `custom` |
| `glassBackdrop` | `native` | `none` `wallpaper` `native` |
| `glassBlur` / `glassSaturation` / `glassNoise` | 24 / 180 / 3 | 0–60 / 100–250 / 0–12 |
| `glassFlowSpeed` / `glassBlobScale` / `glassFlowWhen` | 100 / 100 / `expanded` | 0–200 / 60–160 / `always` `expanded` |
| `glassRim` `glassSheen` / `glassSpecular` `glassContrastGuard` / `glassMorph` | 关 / 开 / `smooth` | `smooth` `soft` `liquid` |
| `glassRimWidth` / `glassColor1` `glassColor2` `glassColor3` | 1.5 / 空 | 1–3，每档 0.5 / 颜色 |
| `taskbarLook` | `transparent` | `transparent` `theme` |
| `panelFade` | 关 | 起点 45（0–90）、终点 96（起点+5 到 100）、最淡处 100（0–100）、玻璃最淡处 40、曲线 `smooth`（另有 `linear` `easeIn` `easeOut`）、方向 `auto`（另有 `down` `up`）、范围 `expanded`（另有 `expandedAndCollapsed` `all`） |
| `panelFadeTint` / `panelFadeTintColor` / `panelFadeTintColorLight` | `follow` / `#181b23` / `#f5f8ff` | `follow` `custom` / 颜色 |
| `notchRim{Island,Panel}Style` | `off` | `off` `hairline` `glow` `comet` `twin` `aurora` `under` |
| `notchRim{Island,Panel}` 的 `Color` / `CustomColor` / `Width` / `Intensity` / `Motion` / `Status` | 岛 `accent` `#ffd60a` 1.5 70 开 关；面板 `white` `#ffd60a` 1 45 开 关 | `accent` `white` `violet` `pink` `mint` `custom` / 颜色 / 0.5–3 / 10–100 / 开关 / 开关 |
| `notchRingIslandStyle` / `notchRingPanelStyle` | `off` / Mac `hairline`，其他 `off` | `off` `hairline` `glow` `scan` `drip` `progress` `beat` `ticks` `aurora`；后者本机 |
| `notchRing{Island,Panel}` 的 `Color` / `CustomColor` / `Width` / `Gap` / `Intensity` / `Motion` / `Device` / `Status` | 岛 `white` `#ffd60a` 1 2 60 开 关 关；面板 `white` `#ffd60a` 1 3 45 开 开 关 | 颜色同上 / 0.5–3 / 0–6 / 10–100 / 开关 |
| `notchRimPanelSame` / `notchRingPanelSame` / `notchRingIslandBottom` | 关 / 关 / `sides` | 开关 / 开关 / `sides` `full` |
| `notchRingSpaceSwitch` / `notchRingSpaceNumber` | Mac 开，其他关 | 开关，本机 |

另有 `fuyu-setting-presets`（预设，不限个数，按条同步），每条是 `{ id, name, settings, jellyfishStyle?, createdAt, isDefault }`。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 换主题、套预设 | 只改外观的键和水母画风 `jellyfishStyle`，尺寸、行为、快捷键不动；`notchRim*`、`notchRing*` 不在主题里 |
| 恢复默认主题 | 要点两次，4 秒不点自动取消 |
| 导入坏文件 | 分三种说明：不是 JSON、不是主题、版本太新 |
| 玻璃拿不到桌面画面 | 退回普通玻璃，不留黑块 |
| 断网 | 本机主题照用，只有主题市场打不开 |
| 岛贴在任务栏上 | `taskbarLook` 默认 `transparent`：收起时不画底色，字色跟任务栏深浅 |

### Windows 和 Mac 不一样

- 玻璃背后的实时画面：Windows 用桌面复制，Mac 用系统的玻璃视图。
- Mac 不支持方圆角的 CSS，画的是普通圆角；点击区域按画出来的算。
- `accentMode: "windows"` 在 Mac 上读系统强调色，值的名字不变。

### 必须保住的规则

- 预设和「恢复默认」只改外观；预设不限 6 个。`c5a3d4b0f` `0b86b16b2`
- 浅色岛上所有文字都要够对比；实时玻璃上的文字按背景保证可读。`ca610a635` `067f57d87` `88bb6b00e` `c900048e1`
- 面板渐隐时，卡片仍是实心的；渐隐不露出桌面；经典外观的底部是实心的。`e35711a61` `64ad193fb` `3d7069caa` `46f4c69c7`
- 经典外观是纯平色，不带玻璃效果。`727e7ad41` `019fe0106`
- 曜石主题贴顶时没有方角。`051c5cf84`
- 岛离开屏幕边时，上面两个角和下面一样圆。`ac00713de`
- 刘海内圈（`notchRing*`）只在有真刘海的屏上画，模拟刘海不画。`067c8c1ba`
- 任务栏上的条和上面的面板共用一份实时玻璃画面，关掉一边不能让另一边也停。`e92ff2775`
- 扫光没有黑线；玻璃阴影不被窗口边切断。`8d14fb910` `1be6ada66`
- Mac 的模糊范围要和岛的轮廓、圆角一致。`7bd8bd81f` `594d992eb` `f7fe7b3f8`
- 圆角对齐到设备像素。`1aad29af9` `8be98342f` `9278a9fd8`
- 改亮点颜色要作用到真岛，不只是预览。`fe4939622`（新版没有亮点：收起条上没东西时什么都不画，颜色和亮度两项设置也去掉了，用户定）
- 开着设置窗口不能改掉别的窗口的配色。`92c9a2700` `d14ea34c5`
- 设置窗口自己的底色也跟深浅色走。`e84395c3e`

### 数据和接口

- 主题文件：`{ app: "fuyu", kind: "theme", version: 1, name, exportedAt, appearance }`，`appearance` 里可带 `jellyfishStyle`；也认旧名 `fly-island`；名字最长 60；文件名 `fuyu-theme-YYYY-MM-DD-HHMM.json`。
- 命令：`get_windows_accent_color`、`sync_island_glass_frame`、`start_glass_capture`、`set_glass_capture_options`、`stop_glass_capture`。事件：`island-glass-status`、`island-glass-status-request`，两个都是页面之间发的，后台不发。

测试：`tests/unit/settings/` 的 `appearance-theme`、`appearance`、`theme-mode`、`reset-settings`、`custom-font`；`tests/unit/island/` 的 `island-ink`、`glass-palette`、`glass-frame`、`panel-fade`、`island-outline`、`notch-rim`、`notch-ring`、`cover-color`；`tests/unit/core/color.test.mjs`。

## 4. 贴边和全屏

**做什么**：岛缩到屏幕边上只露一条，鼠标碰到再滑出来；全屏时自动让开。
**从哪进**：设置 → 岛屿布局 → 贴边隐藏（页 `behaviorTuck`）；收起按钮；拖到边上。

### 设置项

| 键 | 默认 | 范围 | 同步 |
|---|---|---|---|
| `autoTuck` / `autoTuckSeconds` | 关 / 120 | 1–3600 秒 | ✓ |
| `autoTuckHoldTodo` `HoldAgent` `HoldMessages` / `HoldMusic` | 开 / 关 | 有这些事时不收 | ✓ |
| `autoTuckRetract` / `autoTuckRetractDelayMs` | 开 / 500 | 0–3000 | ✓ |
| `minimizeAction` / `tuckedHoverAction` | `tuck` / `reveal` | `tray` `tuck` / `reveal` `expand` | ✓ |
| `tuckStyle` | `edge` 露 10px | `line` 4px、`hidden` 0px（留 2px 唤醒区） | ✓ |
| `tuckLipHeight` / `tuckLipWidth` | 0 / 0（跟档位） | 2–14 / 80–340 | ✓ |
| `tuckedHoverDelayMs` | 150 | 0–1000 | ✓ |
| `tuckHintStyle` / `Color` / `CustomColor` / `Breathe` | `dot` / `contrast` / `#74d6ff` / 关 | `none` `dot` `glow` / `contrast` `island` `custom` | ✓ |
| `gameDoNotDisturb` | Windows 开，Mac 关 | 开关 | 本机 |
| `gameAutoTuck` / `appAutoTuck` | 开 / 开 | 全屏时收 / 名单里的软件在前台时收 | 本机 |
| `maximizedAutoTuck` / `browserAutoTuck` | 关 / 关 | 开关 | 本机 |
| `gameModeApps` | `[]` | 最多 50 个，动作 `tuck` `quiet` `both`，可加 `onlyWhenFilled` | 本机 |
| `notFullscreenApps` | `[]` | 不当全屏的程序，最多 50 个，只在 Windows 有效 | 本机 |
| `tuckScenesKept` | `[]` | 选「从不」时记住原来开着的场景 | 本机 |

设置页上的「从不 / 只在这些时候 / 闲着就收」不单独存，由上面的开关推出来。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 露一条；鼠标停够时间滑出；移开后收回 |
| 全屏 | 只有全屏程序占着岛那块屏才收；露边条改成完全隐身并点穿；退出全屏自动回来 |
| 名单里的软件在前台 | 全屏或最大化时同上一行；没占满屏幕时露一条，鼠标碰到滑出、移开收回，滑出后悬停、点击、预览照 `expandTrigger` 展开，和平时一样。动作带勿扰（`both`、`quiet`）时只是不弹消息、不自己冒出来，不拦用户自己的操作。还没滑出来时点露出的边也直接展开（FB-196） |
| 岛从贴边滑出来的路上 | 点一下算点在岛上，展开面板，不穿到后面的窗口；停稳后，岛和屏幕边之间的空隙仍然点得穿（FB-196） |
| 浏览器在前台、窗口最大化（开了开关） | 露一条，鼠标碰得到；别的屏全屏时照常收。岛在任务栏上时浏览器那个开关照收，最大化那个不收 |
| 全屏里用户叫出岛 | 收起后马上再贴边 |
| 用户自己收的 | 退出全屏后保持收着 |
| 来消息 | `revealOnMessage` 开着就滑出来，预览结束重新计时 |
| 贴左右侧 | 缩成 12×72 的把手；展开前是 44px 宽的竖条 |
| 判断不了前台窗口 | 按没有全屏处理 |

全屏检测每 0.8 秒看一次，岛没开也没人要勿扰时不看。

### Windows 和 Mac 不一样

- Windows 综合系统通知状态和窗口大小判断；Mac 看前台窗口和所在屏。
- `notFullscreenApps` 只在 Windows 有效。
- 刘海岛贴边：真刘海缩进刘海里，模拟刘海露 6px。

### 必须保住的规则

全屏怎么认：
- 没铺满屏的全屏游戏（4:3、放大工具）也要让。`e4f768e3c`
- 无标题栏或自绘标题栏的窗口最大化，算最大化，不算全屏；自己把窗口拉满、但还留着可调边框的也不算。`cd9fbbf91` `9f4709638` `42af5da8d`
- 开始菜单、搜索不算全屏；浮屿自己的截图选区不算游戏。`286fde89a` `b0043bc90`
- 画中画这类置顶小窗不挡住判断。`322d3ecb7`
- 「不当全屏」的程序在后面铺满时，切窗口不进勿扰。`3a26cd47f`
- Mac 上带标题栏的、有刘海屏的全屏都要认出来。`b29fef575`

哪块屏：
- 只为岛所在屏的全屏贴边；别的屏全屏时，点岛和切页岛都不消失。`2f0e37123` `0aed0b0dd` `98d523380`
- 别的屏全屏时，不收展开的岛，也不放掉焦点。`cbca96c7a`
- 贴边的岛归哪块屏，看它放的位置，不看露出的那一条。`0090bdc1e`

收和放：
- 全屏期间，用户打开的岛只收一次。`575a29f43`
- 全屏里叫出再收起，要立刻再贴边并点穿。`78d768d9a`
- 自动贴边探出后，鼠标移开约 0.6 秒收回；滑回去之前鼠标又回来要能展开。`fb54bc499` `fe714bc60`
- 被鼠标叫出来的岛，露边条原来的位置、它靠岛一侧 20px 以内的缝（岛宽范围内）都算在岛上，鼠标停在那里不收回；真的离开才按原来的延时收回，上边距调大时停在更远的缝里算离开。这段只判断鼠标在不在，不接点击；在缝里按下（没开文件接收时）算离开，松手不算回来。C352
- 自己贴边的岛开着悬停展开时，碰边只叫出岛，离开再回来或点一下才展开；浮岛和贴着边的岛一样，从缝里移到岛身上不算回来。C352
- 收回后鼠标一直没动过，不再滑出来，动一下才行；岛自己滑到鼠标底下不算鼠标进来。C352
- 滑出完（至少 320ms）再展开。`807cc4a00`
- 贴边时露出的那条不带内容，悬停只探出。`a5c5d1ebb`
- 上下叠着的两块屏：贴边时原地裁剪，不伸进另一块屏；上面那块屏的底边也能停靠。`3cdd0da60` `bd298f0e0`
- 未读只算新到的邮件，看过预览不算已读。`b95371005` `a860c8c06`
- 拖过的岛也从顶边滑出，托盘「显示」能叫出来。`c419a8416`
- 拖到顶边以上会吸回来。`a86d8604b`
- Mac 全屏时，贴边的岛不反复弹出。`beb6efa8a`
- 露出的那一条保持圆角，150% 缩放下边缘也平滑。`9c9ba8f59`
- 应用名单里粘完整路径也认，存的时候只留文件名。`aedad9a77`

测试：`tests/unit/island/` 的 `tuck-mode`、`tuck-hold`、`tuck-lip`、`tuck-recall`、`game-mode-tuck`、`game-mode-apps`、`island-automation`、`side-column`；`crates/fuyu-platform/src/fullscreen_match_tests.rs`；`island/side.rs`、`top_edge.rs`、`bottom_edge.rs`、`visibility_watch.rs` 的内联测试。

接口：事件 `island-edge-changed`、`island-top-attachment-changed`、`island-top-tuck-clipped-changed`、`island-bottom-tuck-clipped-changed`、全屏变化事件（内核 `FOREGROUND_FULLSCREEN_CHANGED_EVENT`）；命令 `get_island_edge`、`set_island_edge`、`get_island_top_tuck_clipped`、`get_island_bottom_tuck_clipped`、`set_island_side_column`。

## 5. 托盘 / 菜单栏图标

**做什么**：点图标弹出一张卡片，里面有岛的开关、常用功能、插件命令、重启和退出。
**从哪进**：Windows 托盘，Mac 菜单栏；左键右键一样。

### 设置项

| 项 | 默认 | 范围 | 存在哪 | 同步 |
|---|---|---|---|---|
| 显示图标 | 显示 | 开关 | 数据目录 `tray-icon.json` 的 `{ "visible": bool }` | 本机 |
| 卡片样式 | `entry` | `entry` `status` `compact` | `fuyu-tray-menu-layout`，纯字符串 | ✓ |
| 插件卡片 | 空 | 插件 id 数组，顺序就是显示顺序 | `fuyu-tray-plugin-cards` | 不在同步名单里 |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 失焦、再点图标都关；闲置 2 分钟后销毁窗口 |
| 开关类（岛、拉回最前、暂停剪贴板） | 点了卡片不关；其余点了就关 |
| 功能关着 | 格子变灰，点了去设置里开 |
| 没有插件命令 | 不显示那一段；最多 8 条命令、4 张插件卡片 |
| 卡片打不开，或显卡进程不稳 | 弹系统菜单：有插件命令时先列命令（最多 8 条）和一条分隔线，再是显示 / 隐藏岛屿、设置、退出，Windows 多一项兼容渲染重启 |
| 有新版本 | 卡片上显示，点了去更新页 |
| 岛关着 | 图标一定显示，不管用户存的选择；点「显示岛屿」会把岛的开关打开 |
| 图标藏着（岛开着） | 再次打开浮屿：显示岛，并打开设置的通用页 |
| `tray-icon.json` 坏了 | 按显示 |

Mac 不一样：图标是 52×36 的单色模板图，跟着水母画风换，最后一次的图存在 `tray-mark.bin`；卡片是不激活的面板。提示文字「Fuyu」，开发版多「开发版」。

### 必须保住的规则

- 左键右键都开卡片，不再弹系统右键菜单。`c65a230b7`
- Mac 上点图标不激活浮屿、不崩。`1c0ec489b` `fec9ed290` `e0b74894b`
- 混合缩放的多屏上，卡片大小和位置要对。`ee969f01f`
- 从托盘能叫回拖过的、贴边的、退到后面的岛。`c419a8416` `9a6832153`
- 显示或隐藏岛的同时鼠标划过托盘图标，不能卡死；菜单上的「显示 / 隐藏岛屿」要对得上。`1c01c1fd2`

接口：命令 `tray_menu_state`、`tray_menu_action`、`tray_menu_resize`、`tray_menu_set_commands`、`island_menu_open` / `close` / `rows` / `action`、`set_tray_language`、`set_tray_mark`、`get_tray_icon_visible`、`set_tray_icon_visible`；事件 `tray-menu-state`、`tray-menu-open`、`tray-menu-open-page`、`island-menu-action`。`tray_menu_action` 的动作名、可打开的页（`todo` `notes` `calendar` `file-shelf` `agent`）、截图延时（3 / 5 / 10）都有白名单，别的报错。

测试：`tests/unit/island/tray-menu.test.mjs`、`tray-mark.test.mjs`、`collapsed-menu.test.mjs`；`tray_menu/cards_tests.rs`、`place_tests.rs`，`tray_menu/mod.rs`、`commands.rs`、`tray.rs`、`tray_mark.rs`、`tray_visibility.rs` 的内联测试。

## 6. 设置窗口

**做什么**：改所有设置，带搜索、四种排法。
**从哪进**：托盘、岛的右键菜单、图标藏着时再次打开浮屿、别的窗口的「去设置」。

### 设置项（窗口自己的）

| 项 | 默认 | 范围 | 存在哪 |
|---|---|---|---|
| 排法 | `classic` | `classic`、`island`、`fuyu:columns`、`fuyu:seven`，或插件给的 `<插件>:<id>`（最长 64） | `fuyu-settings-layout` |
| 位置和大小 | 以岛为中心 1120×760，其他排法 980×720 | 大小每种排法各记一份，最多 16 份，`classic` 和 `island` 的不会被挤掉；位置只有一份 | 数据目录 `settings-window.json`：`{ version: 2, x, y, width, height, maximized, layout?, sizes: { <排法>: { width, height } } }` |
| 最近改过 | 空 | 最多 5 个字段名 | `fuyu-settings-recent` |
| 看过的更新提示 | — | — | `fuyu-settings-whats-new` |
| 关于页上次的标签 | `overview` | 5 个标签 | `fuyu-about-tab` |

这几项都不在同步名单里。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 打开停在「概览」；改了立刻生效，没有保存按钮 |
| 带着目标打开 | 直接停在那一页；请求 10 秒内有效，读一次就删 |
| 已经开着 | 还原最小化、拿到前面，跳到要的页 |
| 功能关着 | 那一页显示「没开」和打开的开关 |
| 平台不支持 | 整页不显示，也搜不到 |
| 插件排法没加载出来 | 等 0.3 秒，退回经典；崩了也退回并说明；`Ctrl/⌘+Shift+L` 强制换回 |
| 前端迟迟不显示 | 0.6 秒后由后台强制显示 |
| 外接屏拔了 | 退回岛所在的屏；标题栏至少留 120×24 在屏幕里 |
| 断网 | 设置照改，只有市场、更新这些页报错 |

按键：Esc 关窗；`Ctrl/⌘+F`、`Ctrl/⌘+K` 到搜索框；Mac 另有 ⌘W 关、⌘M 最小化。

Mac 不一样：用系统红绿灯和半透明侧栏；开着时出现在 Dock 和 ⌘Tab。Windows 用自己画的窗口按钮。

### 必须保住的规则

- 渲染好才显示，不闪白。`6a083d53e`
- Esc 先关里面的弹窗、菜单，再关窗口。`d820722a4` `e7cfe8a3c` `c966b9f1d`
- 输入法选字时的按键不触发快捷键。`9e7c74bce` `09eda12b5`
- 跳转停在对的页，从概览进去也对。`0717a8bd0` `982d3bd35`
- 「全部重置」保留待办项目。`3c97f11ac`
- 再次打开不越来越小。`67200bd3f`
- 混合缩放的屏上尺寸要对。`8f16e4f37`
- 窄窗口下按钮、标签、标题不溢出。`370f51ac6` `9246b4b13` `044c70f79`
- 顶部能拖动窗口，并避开 Mac 的红绿灯。`ca319bbc8` `793e28581`
- Mac 上设置开着时有 Dock 图标。`92cf739c5` `3a141579e`
- 每种排法右上角都有换排法的菜单；概览也有搜索框。`501fd1ddd` `1aa8a6195`
- 在设置里拖岛的大小，岛不塌。`de961a198`
- 录快捷键：Mac 的 Option 字符、Windows 的 Alt+Space 都要录得对；冲突要说清楚和谁冲突。`3125797ca` `20c4174b6` `db81aeea3` `17fedcfbf`
- 恢复备份的结果要说清楚；导出的文件名能直接用。`95ed46b99` `4795aed0a`
- 市场里加的组件马上显示。`5b2827f4c`
- 关闭按钮重开后不留悬停样子。`66bf6cdd8`
- 不能滚动的容器不许被滚走；很高的插件页要能滚。`5f7520213` `bbfe074cd` `e3a0c0e80`

接口：命令 `open_settings_window`、`show_settings_window`、`set_settings_window_layout`、`quit_island`；事件 `settings-window-reopened`；键 `fuyu-settings-focus`（`{ section, requestedAt, plugin?, tab?, … }`）、`fuyu-position-reset`、`fuyu-panel-preview`。

测试：`tests/unit/settings/` 的 `settings-window`、`settings-focus`、`settings-search`、`settings-columns-layout`、`settings-island-layout`、`settings-seven-layout`、`settings-controls`、`settings-whats-new`、`shortcut-conflicts`、`feature-boundaries`、`reset-settings`；`settings_window/tests.rs` 和 `bounds.rs`、`sizing.rs`、`focus.rs` 的内联测试。

## 7. 首次引导

**做什么**：新装第一次启动时在真岛旁边一步步带着选样子、开权限、装插件；升级后换成「这版有什么新」。
**从哪进**：新装自动弹；版本比看过的新时自动弹；空岛的打招呼也能打开。

步骤：`hello` → `shape` → `outfit` → `permissions`（只在 Mac、且有要开的权限时）→ `play` → `release`。版本更新走 `whatsNewNotes` → `whatsNewForms`（可跳过）。`release` 这一步上有两个可选入口：`agentSetup`（选了 Agent 才有，进 `agentCards` → `agentConnect` → `push` 三步，都能跳过）和 `mail`（选了邮件才有，去设置）。

没有可调的设置项。状态都只存本机：

| 键 | 内容 | 有效期 |
|---|---|---|
| `fuyu-onboarding-guide-version` | 看过的版本 `{ seenVersion }` | 一直 |
| `fuyu-onboarding-mode` | `{ mode, fromVersion, requestedAt }`，`mode` 是 `firstRun` / `whatsNew` | 15 秒，过期按 `firstRun` |
| `fuyu-onboarding-director` | 指挥真岛：`expand` `collapse` `tuck` `reveal` `notify` | 5 秒 |
| `fuyu-onboarding-welcome` | 让岛打招呼 | 5 秒 |
| `fuyu-onboarding-demo` | 岛播演示内容，引导每 3 秒续一次 | 7 秒 |
| `fuyu-onboarding-original` | 演示前的原样 `{ place: { islandForm, position, demoForm? }, sides: { sideDocks, pages } }` | 演示放回原样或用户接手就删；还在说明没放回，启动时先接过 `settings.json`，用户后来没改过的才放回，不碰功能开关 |
| `fuyu-onboarding-bundle` | 推荐套装，JSON 数组 | 不过期；空了就删掉这个键 |

| 情形 | 表现 |
|---|---|
| 平常 | 透明遮罩铺满岛所在的屏，只有卡片接鼠标，别处点得到桌面 |
| 老用户没有版本记录 | 只记下当前版本，不弹 |
| 断网、运行环境下不来 | 给离线办法：手动导入文件，或先用空岛开始 |
| 正在装插件时关 | 先确认，再取消没装的 |
| 引导崩了或被杀 | 演示内容 7 秒后自己停；演示改过的岛的位置、形态、侧边翼和页面，下次启动时先放回原样 |
| 前端没显示 | 2 秒后后台强制显示 |

平台差异：第一次启动清桌面，Windows 是最小化全部窗口，Mac 是隐藏其他应用；清过的，关掉引导时还原。遮罩在 Windows 铺工作区，在 Mac 铺整块屏。

### 必须保住的规则

- 引导随时能关；正在装插件时先确认。`f76978785` `a85e310e5`
- 演示结束后，岛停靠的边、顶部间距、形态、侧边翼和页面都和演示前一样，中途断电也一样（0.4.2-beta.2 起）。
- 只有第一次启动才清桌面；做过的选择能撤销。`4fea34575`
- 小屏、高缩放下卡片和「下一步」都看得见，不被岛盖住。`9ab5f92fa` `26a44cc78` `3f701e94f`
- Mac 混合缩放的多屏上，卡片避开菜单栏和 Dock 的边距要对。`0be3c80b6`
- 离线装插件的计数要对。`c4aa7899f`
- Mac 关掉引导后，第一下点岛就展开；焦点还给原来的应用，那个应用已退出就不还。`62a38a9fc` `445f3c444`

接口：命令 `open_onboarding_window(clearDesktop?)`、`show_onboarding_window`、`set_onboarding_card_rects`；事件 `onboarding-island`（岛在遮罩上的位置）、`onboarding-insets`。

测试：`tests/unit/settings/` 的 `onboarding-flow`、`onboarding-placement`、`onboarding-personas`、`onboarding-bundle`、`onboarding-director-close`、`onboarding-install-runner`、`onboarding-market-queue`、`onboarding-offline-batch`、`onboarding-whats-new-span`；`onboarding_window/mod.rs`、`overlay.rs` 的内联测试。

## 8. 侧边翼

**做什么**：屏幕左右各一个把手，悬停或点开出图标条，再开出抽屉显示一页。
**从哪进**：设置 → 岛屿布局 → 侧边翼（页 `sideDocks`），默认两边都关。

### 设置项

都在一个键 `fuyu-side-docks`（`version: 1`，和默认一样时删掉这个键），属于可选同步组。

| 字段 | 默认 | 范围 |
|---|---|---|
| `left` / `right` 的 `enabled` | 关 / 关 | 开关 |
| 每边的 `along` / `pinned` / `lastPage` | 0.5 / 否 / 无 | 0.14–0.86 |
| `stages` | 3 | 3 / 2 |
| `trigger` / `autoDrawer` | `hover` / `auto` | `hover` `click` / `auto` `hover-item` `click` |
| `hoverDelayMs` / `leaveDelayMs` | 200 / 360 | 0–600 / 150–1500 |
| `drawerWidth` / `drawerHeight` | 380 / 540 | 300–520 / 400–660 |
| `handleWidth` / `handleHeight` / `handleOpacity` / `handleDot` | 9 / 84 / 78 / 开 | 6–16 / 56–160 / 20–100 |
| `outerRadius` / `gap` | 14 / 6 | 6–22 / 0–14 |
| `appearance` / `theme` / `material` / `surfaceOpacity` | `follow` / `dark` / `glass` / 82 | `follow` `custom` / `dark` `light` / `glass` `solid` / 45–100 |
| `stripStyle` / `headerStyle` / `density` | `label` / `full` / `cozy` | `label` `icon` / `full` `icons` `minimal` / `cozy` `compact` |
| `quickStripItems` | 待办、剪贴板、中转、新待办 | 最多 5 个 |
| `dragDropShelf` / `hideInFullscreen` | 开 / 开 | 开关 |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 只有把手；移开 0.36 秒后收回；钉住就不收 |
| 没有页放在这边 | 没有图标条，打开直接是抽屉，里面是空的提示和去设置「侧边翼」的按钮 |
| 岛吸在同一侧 | 这一边不出现 |
| 某一侧关了 | 放在那一侧的页回到岛的顶部 |
| 全屏 | 默认隐藏；岛关着时侧边翼照常可用 |
| 多屏 | 只放在最外侧：主屏那一侧是外边就放主屏，否则放最外的那块屏 |
| 窗口关闭请求 | 只藏起来；开关关掉才销毁 |

Mac 不一样：是 NSPanel，显示时不拿键盘。

### 必须保住的规则

- 一次滑动只切一页。`7c2dde299`
- 翻页箭头在两侧；收起图标朝着边缘并带提示。`b4285da87` `f53d0d7c7`
- 300px 的窄抽屉也能用，看得出能横滑。`060299a8b` `903ab151d`
- 全屏时隐藏。`323bb94f7`
- Mac 上不用先点一下就有悬停样子。`10507fe2e`
- 显示器变化后要重新摆好。`690f2140a` `76e5be36d`
- 插件图标读不到时用备用图标，并按 3 / 10 / 30 / 60 / 120 秒重试。`186475ab5`

接口：命令 `set_side_dock_geometry`、`focus_side_dock`、`request_side_dock_page`、`preview_side_dock`、`sync_side_dock_glass`、`start_` / `stop_side_dock_glass_capture`、`set_side_dock_glass_capture_options`；事件 `side-dock-hover`、`side-dock-open-page`、`side-dock-preview`。插件宿主把它也看成岛的窗口，但标记 `surface: "side"`。

测试：`tests/unit/island/side-docks.test.mjs`、`side-dock-action-slot.test.mjs`、`companion-windows.test.mjs`；`side_dock/geometry.rs`、`screens.rs` 的内联测试；`companion_windows/tests.rs` 和 `cases.json`（前后端共用同一份用例）。

## 9. 多屏、缩放和位置

**做什么**：岛放在哪块屏、哪条边、哪个位置，换屏和换缩放后还在原处。
**从哪进**：直接拖岛；设置 → 岛屿布局 → 收起的岛的「吸附到」，紧挨「岛的形态」；「位置与尺寸」只留一行跳过去的链接。选了任务栏时，岛的形态、宽度模式、厚度、上下边距写明在任务栏上不生效。

| 键 | 默认 | 范围 | 同步 |
|---|---|---|---|
| `islandMonitor` | `primary` | `primary` `cursor` `foreground` | 本机 |
| `islandForm` | Mac `auto`，Windows `top` | `auto` `top` `pill` `notch` | 本机 |
| `menuBarPlacement` | Mac `notch`，Windows `below` | `notch` `below` | 本机 |
| `marginY` | 0 | 0–160 | 本机 |
| `dragGrid` | 开 | 拖动时画中线 | ✓ |
| `sideHeightMode` / `sideHeight` | `panel` / 320 | `panel` `content` `custom` / 120–640 | ✓ / 本机 |
| 位置 `fuyu-position` | 无 = 顶部正中 | `{ x, y, edge?, along?, taskbar?, screen? }`：`edge` 是 `top` `left` `right` `bottom`；`along` 0–1；`taskbar: true` 只和 `edge: "bottom"` 一起；`screen` 是 `{ id, left, top?, width, scale }` | 不在同步名单里 |

| 情形 | 表现 |
|---|---|
| 拖动 | 按下移动 4px 或按住 300ms 开始，按住收起条的文字、中间那块或左边的水母都行，拖过之后松手不打开面板；离边 16px 内吸附；离中线 12px 内吸到中线 |
| 拖回顶部正中 ±40px | 清掉记住的位置，回到默认。要在默认那块屏上。Windows 只在顶部留了间距时这样（药丸，或贴顶时调过顶部间距）：药丸离顶边 10px、16px 内就吸附，不回默认的话原地按久一点松手就贴到顶边、看着像刘海；没留间距时 Windows 照样记住新位置（C353） |
| 跟随鼠标 / 前台窗口 | 只有收起、没在拖时跟；每 0.3 秒看一次，连续两次都在同一块新屏才移（约 0.3–0.6 秒）；屏幕布局刚变 2 秒内不跟 |
| 显示器变化 | Windows 收到系统消息后 0.4 秒和 2 秒各摆一次；Mac 每 2 秒比较一次 |
| 记住的屏不在 | 临时放到主屏，原位置不删，屏回来再放回去 |
| 岛的位置读坏 | 按没有处理，回顶部正中 |

### 必须保住的规则

- 两块同型号的屏要认得清：单独拔、换分辨率、同时接回都不串。`0d8fbc4c3` `8e576e772` `9fa96239e` `54aec2182` `af61d8eb9` `668579bbb`
- 外接屏不在时回主屏，形态正确，记住的位置不丢。`8389e8a85`
- 贴边的岛留在原来的屏和边。`1644bbf58`
- 岛在哪块屏，按露出来的部分算。`f36a809f8`
- 重置位置后不被旧位置拉回去。`bad5242cb`
- 靠边展开时整个面板都在工作区里，收起回原位。`afcb3fba7`
- 展开、切页时岛不左右抖。`4e34e46d2` `97ffaede0` `318f13339`
- 岛的大小不是 100% 时，拖卡片、页签高亮、面板高度都跟手，不能缩放两次。`e01c98dac` `3c87d3b1b` `7a8fc24e5`
- 调大小时那排按钮，选「最大」后仍在屏里、仍能点。`35227eb8f`
- 最宽的面板要给顶部倒角留位置。`3f087d153`
- Mac 用逻辑点算坐标。`57cbeea67`
- 岛和保存的设置对不上时自己补：收到设置变化、回到正中之后、窗口重新可见时，0.3 秒后核对一次，漏掉或发失败的才补发，对得上不发（C353）。
- 选「刘海」先换形再回正中，藏着时也生效；拖离刘海恢复普通样子。`1619c0d7f` `2d208241e` `7342a92ed` `0d2812ccd`
- 旧的 Mac 设置里没有形态、又有真刘海的，按刘海。现在的做法是读成 `auto`；`menuBarPlacement` 存的是 `below` 时读成 `top`。`f3f81c95c`
- 刘海岛 = 刘海宽 + 两翼；内容从刘海下面开始，页头不和刘海重叠。`dae700a5b` `15337736d` `e7830ff48` `bc13e55bd`
- 任务栏上的岛：能拖回去、不带阴影、面板打开时那一条不变、遇到全屏不跳。`e4605e2d6` `762379eea` `22c21f7ee` `3a6b43b89`
- 任务栏上的岛：收起时没有外阴影，`taskbarLook` 是 `transparent` 时也没有玻璃底和描边；悬停只变宽不变高，悬停卡片也不带阴影；展开时压在别的任务栏组件上面。`094a976e2` `13ed37f0f` `617761e54` `a6232026b`
- 把岛放到任务栏上时不能卡死；占位和改宽度、撤掉占位要排队，不能留下错的或没人管的空位。`4162762ea`
- 找任务栏空位时，盖住任务栏九成以上的窗口或元素（透明化工具、整条背景）不算障碍；分组元素（`TaskbarFrameRepeater`）看里面的按钮，不拿分组本身当按钮；任务按钮、托盘、小组件、别家正常大小的任务栏工具都不能压住，归任务栏所有的窗口和嵌在任务栏里的子窗口（Argus Monitor、TrafficMonitor）都算。FB-178
- 任务栏读失败时沿用上一次的结果 30 秒，再读不到就只在托盘旁边、任务栏后半段里找位置，不说放不下；进不去时设置里按放不下、藏起来、没有任务栏、读不到分别说明，原因写进 `island-visibility.log`。FB-178
- 任务栏放不下整条时不贴底边：先按最长的那段空位收窄收起条（项目收进「+N」、文字截短），短于 160（条本来更短时按它自己的宽度）就缩成 44 宽的图标（状态灯那一格），点它或悬停照常展开；有消息、提示或提醒时那一格换成它的图标，点它执行那条自己的动作；右键菜单、拖走和手势同整条；空位回来自动变回整条。变窄立刻跟，变宽、从图标变回整条要多出 24，从底边回任务栏要多出四分之一个图标宽，免得在临界处来回跳。只有连图标都放不下、任务栏藏起来或读不到时才贴底边。FB-186
- Windows 任务栏在屏幕顶部时，岛放在任务栏下面，不被盖住。`1c9f1433d`
- 任务栏上的东西：无标题栏窗口最大化不当全屏；每条任务栏各自看有没有被盖住。`8e9823e56` `77b51a0d0`
- Mac 上拖岛不触发系统的窗口平铺，拖动中不跳。拖动不用按修饰键，和 Windows 一样；早先「按住 Control 0.2 秒」（`7ffcab805`）的做法已经去掉。`2fc4422f3` `48ac0bdf6`
- 拖动辅助线只有两条中线。`74535e609`

接口：命令 `start_island_drag`、`reset_island_position`、`get_island_notch`、`get_island_auto_form`、`get_island_top_inset`、`get_island_top_attachment`、`get_island_stage_align`、`get_island_taskbar`、`start_` / `end_island_taskbar_drag`、`get_drag_grid_state`；事件 `island-position-changed`、`island-position-cleared`、`island-drag-edge-hint`、`drag-grid-state`、`island-notch-changed`、`island-auto-form-changed`、`island-stage-align-changed`、`island-taskbar-changed`、`island-space-switched`。

测试：`tests/unit/island/` 的 `menu-bar-placement`、`island-form-migration`、`stage-align`、`strip-geometry`、`taskbar-bar`、`panel-free-snap`、`notch-settings`；`island/position_screen_tests.rs`、`island/tests.rs`，以及 `follow.rs`、`screen_watch.rs`、`drag_grid.rs`、`drag_hint.rs`、`island_monitor.rs`、`stage_fit.rs`、`taskbar.rs` 的内联测试。

## 10. 动效

**做什么**：岛开合、悬停、换页、组件出场的动画。
**从哪进**：设置 → 岛屿布局 → 动画（页 `behaviorMotion`）。

| 键 | 默认 | 范围 |
|---|---|---|
| `islandMotion` | `unified` | 另有 `pop` `lively` `spring` `snappy` `soft` `unfold` `grow` `smooth` `fast` `bouncy` `none` |
| `islandHover` | `bounce`；老设置里开合是 `none` 的按 `none` | 另有 `near` `subtle` `bold` `drop` `touch` `none` |
| `islandBounce` / `islandMotionSpeed` | `regular` / 1 | `subtle` `regular` `bouncy` / 0.5–2 |
| `widgetEntrance` / `widgetDataMotion` | `shuffle` / 开 | 13 种 / 开关 |
| `pageSwitchPanel` / `pageSwitchSettings` | `fade` | `carousel` `fade` `ripple` `wipe` `sheen` `pixel` `none` |
| `pageSwitchIndicator` / `pageSwitchSpeed` | `slide` / `fast` | `stretch` `slide` `jump` / `fast` ×0.7、`normal`、`slow` ×1.4 |
| `pageSwitchDirectional` / `noticePulse` | 关 / 开 | 开关 |

全部同步。

可量的数：

| 动作 | 数值 |
|---|---|
| 默认展开 | 560ms；弹簧周期 0.5 秒，阻尼宽和圆角 0.6、高 0.64；内容从 50% 放大，淡入 300ms |
| 默认收起 | 400ms；弹簧周期 0.3 秒，阻尼 0.8 / 0.9 |
| 默认悬停 | 宽 +18、高 +2；周期 0.24 秒，阻尼 0.54 |
| 贴边滑动 | 320ms |
| 通用时长档 | 120 / 160 / 240 / 420ms |
| 收起后缩原生窗口 | 等 600ms ÷ 速度倍数 |

减少动画（系统设置开了，或省电模式是 `saver`）：展开 ≤240ms、收起 ≤160ms、不回弹；换页变淡入；指示条直接跳；位移和缩放去掉，淡入淡出留着。Mac 上开合时跟屏幕刷新率走（最高 120Hz），Windows 不需要。

### 必须保住的规则

- 减少动画时仍留一小段淡入，不是全部关掉。`6771bcf57` `06a95dfc9`
- 动画被打断或卡住，要落到终点；Mac 第一次展开也有动画。`06119eef7` `c0166e4f9`
- Mac 上高度和圆角也要一起动。`fa652f304`
- 开合时文字不抖、不糊。`458dc912e` `063e327dd` `cfeaed425` `7acb719f1` `e359c2a60` `e1e116399`
- 弹一次就停，不来回晃。`3090f1536`
- 悬停变大不跳，里面的内容不动，紧接着展开也不丢动画。`d28dd31f9` `4dde7461a` `3f92815bb` `b656511e3`
- 换页默认只淡入；切页改高度时底部不被切掉。`0d4516ee9` `9a891bfcc` `46dc9c0eb`
- 收起闲着时不跑动画、不耗显卡。`72be3de26` `ac6460ebc`

测试：`tests/unit/island/` 的 `island-motion`、`motion-tokens`、`reduced-motion`、`island-hover`、`page-switch`、`widget-entrance`、`island-idle-animations`、`notice-rim-pulse`；`tests/unit/core/refresh-scheduler.test.mjs`（省电模式的刷新间隔）。`motion-tokens` 和 `reduced-motion` 有一部分查的是 CSS 文件本身，搬的时候只取数值。

## 11. 无障碍

没有单独的设置项，跟系统的「减少动画」「减少透明度」和键盘走。

| 情形 | 表现 |
|---|---|
| 用鼠标点 | 按钮不显示焦点框 |
| 按过 Tab | 显示焦点框（`data-input-modality` 在 `pointer` 和 `keyboard` 间切换） |
| 岛没有焦点 | 方向键不起作用，也不为它抢焦点 |
| 有弹窗 | Esc 只关弹窗 |
| 对比度 | 岛上文字按底色自动取黑白；自选颜色低于 4.5:1 时提示 |

平台差异：Windows 不跟「文本大小」放大（见第 2 节）；字号用 `fontScale`。Mac 的快捷键写成 ⌃⌥ 这样的符号。`20f4f60b4`
屏幕阅读器实际读出来的效果**没核实**。

### 必须保住的规则

- 焦点框看得见；Tab 能走完；方向键一次走一步；关掉弹层后焦点回到原来的按钮。`29c505991` `67c95d316` `d5dcea148` `0462d5660`
- 关掉大图，焦点立刻回去。`d6e3c84a5`
- 确认框打开时焦点在「取消」。`e7cfe8a3c`
- 输入法组字时，回车和 Esc 归输入法。`9e7c74bce`
- Mac 的悬停样子和光标不抢键盘。`f45d2160d` `f0b4c87ac` `af2c5cf2a` `156f98316`

测试：`tests/unit/core/ime-key.test.mjs`、`tests/unit/island/island-overlay-dismiss.test.mjs`、`island-ink.test.mjs`、`reduced-motion.test.mjs`。焦点顺序只在 `tests/regression/` 的页面里测，不是纯规则，搬不走。

## 12. 多语言

**做什么**：全部界面中英两种。**从哪进**：设置 → 通用的语言。

| 键 | 默认 | 范围 | 同步 |
|---|---|---|---|
| `fuyu-locale` | 跟系统语言：`zh*` 是中文，`en*` 是英文，都不是用中文 | `zh-CN` `en` | ✓ |

| 情形 | 表现 |
|---|---|
| 换语言 | 所有窗口、托盘、系统通知一起换，不用重启 |
| 后台 | 启动时先读 `settings.json` 里的 `fuyu-locale`，没有就读数据目录 `ui-language.json`（页面上次用的语言），之后岛窗口调 `set_tray_language` 或设置里的 `fuyu-locale` 变了都会改；后台只有这一个语言 |
| 出错 | 命令返回 `{ code, args?, detail?, message }`，按 `code` 显示中英文案；不认识的 `code` 显示英文 `message`；老命令返回的纯字符串也认 |
| 系统或外部程序的原话 | 放在 `detail`，原样显示，不翻译 |
| 用户自己写的内容 | 从不翻译 |

两边的判断不完全一样：页面只认 `zh-CN` 和 `en` 两个存的值，别的重新按系统判断；后台把 `en` 开头的都当英文，其余都当中文。

### 必须保住的规则

- 错误和提示都有中英两份，不漏一种。`71db83959` `396ae9bdc`
- 岛只加载核心和引导两份文案；设置的文案只在设置、引导、插件试用窗口加载；岛用到了没加载的文案会崩。`86d6cc411` `564aae57a` `ee6b486b4` `46408c1d3`
- 错误 `code` 发布后不改意思。（契约，不是某次修复）

测试：`tests/unit/settings/i18n.test.mjs`、`tests/unit/system/native-error.test.mjs`、`tests/unit/island/island-core-copy.test.mjs`；`crates/fuyu-kernel/src/locale.rs` 的内联测试。

## 13. 和文档对不上的

| 文档 | 文档写的 | 代码 |
|---|---|---|
| `docs/design/island.md`「顶边贴合」 | 展开方式默认「点击」，悬停延迟默认 300 / 400ms | 新装是悬停、0 / 0；文档的值只对老设置成立 |
| 同上 | 面板高度 306–546（后面又写 360–640），默认 490；宽度 480–800，默认 560 | 新装 320 / 800，上限 4320 / 7680 |
| 同上「所有页面统一尺寸」 | 每页都是面板宽度 × 面板高度 | 宽一样；Agent、剪贴板、待办、日历和三个官方插件页有自己的默认高 |
| 同上 | 折叠宽度 −60 到 +180 | 上限 +7340 |
| 同上 | 刘海两侧最宽 100–170 | 上限 3720 |
| 同上 | 悬停效果默认「靠近就鼓」（同一篇另一处写「碰到弹一下」） | 新装是 `bounce` |
| `docs/design/settings.md` | 收起时保持深色「新装默认开」 | `collapsedDark` 新装是关 |
| `docs/architecture/contracts/island.md` | `islandHover` 的取值没有 `bounce`，缺省 `near` | 有 `bounce`，而且是缺省 |
| 同上 | `glassColorStrength` 缺省 70 | 30 |
| 同上 | `messageNotice` 默认 `line` | 新装 `banner`；老设置缺字段才是 `line` |
| 同上 | `islandForm` 缺省 `top` 的一条没注明已被后面的「自动形态」改掉 | Mac 缺省 `auto` |

## 14. 没核实的

- 没有在真机上跑过，画面、手感、多屏插拔都是从代码和提交说明读出来的。
- Mac 的行为只读了代码。
- 岛关着时换语言，托盘是否马上跟着换（代码里设置一变就会刷新托盘，没有跑过）。
- 屏幕阅读器的实际朗读。
- 上面列的测试没有跑，只确认文件在。
