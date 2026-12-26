# 插件自己画贴边条

[Rust 示例](rust/src/lib.rs)在工作区底边放一条横向计数器。[Node 示例](node/src/index.ts)把计数器放在右边栏。两个包各有一个 `open` 命令。启用后，从托盘或搜索里打开。点「加一」「撤销」「清零」改数字，点「关闭」调用 `island/v1.close_window`。关闭时用这次点击所属窗口的 id。

条和栏都覆盖工作区，不预留桌面空间。其他应用最大化后仍会铺到它们下面。没有自动隐藏、拖宽和避让其他插件的功能。停用插件会一起关闭窗口。

## 清单怎么写

沿用 `plugin-window/v1` 的 `window = "small"`。把 `edge` 和 `window` 放在同一层。Rust 读清单时才会把这些键收进 `PointEntry.extra`。用 `fuyu_contracts_island::EdgeWindow::of(&point)` 区分普通窗、贴边窗和错误声明。

[Rust 清单](rust/Cargo.toml)默认贴下边，厚 56，长 328。要换到左边，把 `package.metadata.fuyu.points` 里的窗口换成下面这项。

```toml
points = [
  { kind = "plugin-window/v1", id = "bar", title = { zh = "计数栏", en = "Counter" }, window = "small", edge = { side = "left", thickness = 112 } },
]
```

[Node 清单](node/package.json)默认沿右边铺满。要改成上方的短条，替换 `fuyu.points[0]`。

```json
{
  "kind": "plugin-window/v1",
  "id": "bar",
  "title": { "zh": "计数条", "en": "Counter" },
  "window": "small",
  "edge": { "side": "top", "thickness": 56, "length": 328, "display": "primary" }
}
```

保留命令里的 `view = "bar"`，它要和窗口 id 相同。老主程序可能忽略 `edge`，按普通小窗显示。没有 `edge` 的旧包继续用原来的摆放和尺寸限制。

| 字段 | 写法 |
| --- | --- |
| `side` | 必填。上、下、左、右分别写 `top`、`bottom`、`left`、`right`。 |
| `thickness` | 必填。横条的高或竖栏的宽，整数 1 到 1024。 |
| `length` | 可省。整数 1 到 16384。写了就沿边居中，省略就铺满工作区。 |
| `display` | 可省。省略或填 `"primary"` 都跟随主屏。指定屏幕时填 `screen/v1.displays` 返回的 `displays[].id` 原字符串，最长 512 字节。 |

不要写空值、数字字符串或额外的 `edge` 子键。窗口上不要再写 `width`、`height`、`x`、`y`、`at`、`at_setting`、`beside` 或 `remember = true`。运行时打开省略 `at`，更新省略 `bounds`。旧的自由窗口坐标不会挪动贴边条。

## 屏幕和交互

- 尺寸按逻辑像素填。Windows 按目标屏的 DPI 换算，在扣掉任务栏的工作区内定位。Mac 直接按点算，使用菜单栏和系统 Dock 之外的可见工作区。
- 指定屏幕暂时找不到时先用主屏。屏幕恢复后重新定位。系统给的 id 只保证在连接期间稳定，换接口或换机器时要重新核对。别用屏幕列表的顺序当编号。
- 放不下时按工作区截短。画图时读 Rust 的 `env.frame()` 或 Node 的 `env.frame`。这里的宽高是整块可画区域，逻辑尺寸取整。两个示例都会按实际宽高选择横排或竖排。
- 宿主不加标题栏、拖把或边距，不主动取键盘焦点。按钮、列表行的右键菜单和关闭动作仍交给原来的控件。建议保留看得见的关闭按钮。点穿打开后按住 Shift 或再次打开可以恢复点击。

## 在 Windows 离屏看布局

在仓库根用 PowerShell 7 和 Node 24 以上运行 `./src/fuyu/sdk/examples/edge-bar/preview.ps1 --shoot _shots`。预览读取 Node 示例的界面树，按两份清单的尺寸，用系统绘图库画中英文横条和竖栏。竖栏示意工作区高 720。图只用来看文字和排布。实际字体、主题、点击、焦点、跨屏和拔插效果需要在主程序里确认。
