# 插件自己画贴边条

[Rust 示例](rust/src/lib.rs)在工作区底边放一条横向计数器。[Node 示例](node/src/index.ts)把计数器放在右边栏。两个包各有一个 `open` 命令。启用后，从托盘或搜索里打开。点「加一」「撤销」「清零」改数字，点「关闭」调用 `island/v1.close_window`。关闭时用这次点击所属窗口的 id。

两个示例都打开了自动隐藏。先用命令打开一次，点「加一」，再把鼠标移开。等条或栏收起后，把鼠标停在原来那一段边上，数字还在。也可以再执行一次打开命令。只启用插件不会在屏幕边上放入口。

按住 Rust 底条的上沿往上拉，条会变高。按住 Node 右栏的左沿往左拉，栏会变宽。拖到窗外也可以松手。再试一次移开鼠标、靠边唤出，看看数字和新尺寸是否都保留了。

条和栏都覆盖工作区，不预留桌面空间。其他应用最大化后仍会铺到它们下面。条和栏不会自动避让其他插件。

## 清单怎么写

沿用 `plugin-window/v1` 的 `window = "small"`。把 `edge` 和 `window` 放在同一层。Rust 读清单时才会把这些键收进 `PointEntry.extra`。用 `fuyu_contracts_island::EdgeWindow::of(&point)` 区分普通窗、贴边窗和错误声明。

[Rust 插件](rust/Cargo.toml)在主屏底部居中画一条 Dock。下面两项放在 `[package.metadata.fuyu]` 下。已有 `points` 或 `commands` 时，把对应的条目加到原数组里。

```toml
points = [
  { kind = "plugin-window/v1", id = "bar", title = { zh = "计数条", en = "Counter" }, window = "small", edge = { side = "bottom", thickness = 56, length = 328, display = "primary", auto_hide = true, resizable = true } },
]
commands = [
  { id = "open", title = { zh = "打开计数条", en = "Open counter" }, view = "bar", in_tray = true },
]
```

[Node 插件](node/package.json)沿右边画一条竖栏。把下面的字段合到 `package.json` 的 `fuyu` 对象里。

```json
{
  "runtime": "node",
  "points": [
    {
      "kind": "plugin-window/v1",
      "id": "bar",
      "title": { "zh": "计数栏", "en": "Counter" },
      "window": "small",
      "edge": { "side": "right", "thickness": 112, "auto_hide": true, "resizable": true }
    }
  ],
  "commands": [
    { "id": "open", "title": { "zh": "打开计数栏", "en": "Open counter sidebar" }, "view": "bar", "in_tray": true }
  ]
}
```

命令的 `view` 要和窗口 id 相同。旧包没写 `edge` 时沿用普通小窗规则。旧主程序会拒绝陌生的 `edge` 子键。要兼容不支持拖动的版本就删掉 `resizable`。只支持常驻条的版本还要删掉 `auto_hide`。

| 字段 | 写法 |
| --- | --- |
| `side` | 必填。上、下、左、右分别写 `top`、`bottom`、`left`、`right`。 |
| `thickness` | 必填。横条的高或竖栏的宽，整数 1 到 1024。 |
| `length` | 可省。整数 1 到 16384。写了就沿边居中，省略就铺满工作区。 |
| `display` | 可省。省略或填 `"primary"` 都跟随主屏。指定屏幕时填 `screen/v1.displays` 返回的 `displays[].id` 原字符串，最长 512 字节。 |
| `auto_hide` | 可省。写布尔值 `true` 开启，省略或写 `false` 就常驻。`"true"`、`1`、`null` 都会被拒绝。 |
| `resizable` | 可省。写布尔值 `true` 允许拖动内沿。省略或写 `false` 就固定厚度，四角也都交给插件。和 `auto_hide` 可分别开关。 |

不要写空值、数字字符串或额外的 `edge` 子键。窗口上不要再写 `width`、`height`、`x`、`y`、`at`、`at_setting`、`beside` 或 `remember = true`。运行时打开省略 `at`，更新省略 `bounds`。旧的自由窗口坐标不会挪动贴边条。

## 拖动内沿

- 开启后，朝向桌面的那条边最多留 5 个逻辑像素给鼠标左键拖动。左栏往右拉、右栏往左拉、顶条往下拉、底条往上拉都会变厚。反向拉就变薄。窗口仍贴在原边，长度和居中方式不变。右键和文件拖入仍交给插件。
- 拖动时不会自动收起。窗口收到 Esc 时会取消这次拖动。松手后保留新厚度，范围为 1 到 1024 个逻辑像素，也受工作区限制。临时换到小屏只裁切显示。回到大屏后，原来的厚度还能恢复。
- 每个实例单独记住厚度。自动暂收或用 `update_window` 隐藏后再显示，仍用这个实例的厚度。关闭后重开从清单的 `thickness` 开始。主程序不写入设置。
- 主程序通过 `window_changed` 回报新尺寸，并按新尺寸请求重画。Rust 读 `env.frame()`，Node 读 `env.frame`。把按钮留在拖动区之外。即使允许拖动，也不能用 `update_window` 的 `bounds` 改位置和大小。

## 收起后怎么找回

- 离开整条窗口约半秒后暂收。快速移回会取消等待。拖动、在活动窗口里输入、打开菜单或侧预览时会等你用完。
- 在同一屏的工作区内，靠近原来那一段边，稍停一下。横条只看那段宽度，竖栏只看那段高度。唤出范围从条的外边向里算，最多 6 个逻辑像素。收起时整窗隐藏，没有透明窗口挡点击。展开和收起直接切换。
- 开启自动隐藏时，窗口和唤出范围离屏幕外沿至少 2 个逻辑像素，给系统栏留出入口。系统栏自动隐藏时，从最外沿往屏内退几像素。系统栏常驻时，停在任务栏、Dock 或菜单栏紧挨工作区的一侧。
- 找不到时再用托盘或搜索的打开命令。插件也可以从用户操作里再次调用 `island/v1.open_window`，使用相同的窗口和实例。具名实例在 Rust 里用 `open_instance`。

| 状态 | SDK 看到的结果 | 如何恢复 |
| --- | --- | --- |
| 自动暂收 | 实例保留，`windows` 仍返回 `visible = true`。暂收和唤出本身不发 `window_changed`，也不重复报告打开。 | 靠边停留或再次打开。只写 `visible = true` 不会唤出已打开的窗口。 |
| 主动隐藏 | 调用 `update_window` 把 `visible` 设为 `false`，保留名额，停止靠边检测。 | 由用户再次打开，或在用户操作中把 `visible` 设回 `true`。 |
| 关闭或停用 | 移除实例，关闭事件带 `closed = true`，边缘不再响应。 | 停用后先启用，再用打开命令。 |

自动暂收期间，插件仍可收到尺寸等变化。宽高按展开时整块内容算。别用 `visible` 判断用户此刻是否看得见内容。两端的窗口调用写法见[窗口控制示例](../window-control/README.md)。

## 屏幕和交互

- 尺寸按逻辑像素填。Windows 按目标屏的 DPI 换算，在扣掉任务栏的工作区内定位。Mac 直接按点算，使用菜单栏和系统 Dock 之外的可见工作区。
- 指定屏幕暂时找不到时先用主屏。屏幕恢复后重新定位。系统给的 id 只保证在连接期间稳定，换接口或换机器时要重新核对。别用屏幕列表的顺序当编号。
- 放不下时按工作区截短。画图时读 Rust 的 `env.frame()` 或 Node 的 `env.frame`。这里的宽高是整块可画区域，逻辑尺寸取整。两个示例都会按实际宽高选择横排或竖排。
- 宿主不加标题栏或边距，不主动取键盘焦点。按钮、列表行的右键菜单和关闭动作仍交给原来的控件。建议保留看得见的关闭按钮。点穿打开后按住 Shift 或再次打开可以恢复点击。

## 在本机核对界面树

[两扇模拟窗口的例子](frames.md)给出了 Rust 和 Node 两种写法。先画横条，再画竖栏，回头读横条的尺寸和按钮。点「加一」、改短边，再把长边从 288 缩到 287，看何时只剩「关闭」。全程不用打开浮屿。

## 在 Windows 离屏看布局

在仓库根用 PowerShell 7 和 Node 24 以上运行 `./src/fuyu/sdk/examples/edge-bar/preview.ps1 --shoot _shots`。[预览脚本](preview.mjs)只调用 Node 示例的 `view`。横条取 Rust 清单的长和厚，竖栏取 Node 清单的厚，工作区高按 720 算。系统绘图库画出的中英文图只供看文字和排布，没经过 Rust 假主程序。实际字体、主题、贴边、点击、键盘焦点、跨屏和拔插效果要在主程序里确认。
