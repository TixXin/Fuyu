# 从 Mac 菜单栏打开自己的弹窗

分别在 `rust/` 和 `node/` 里用 `fuyu plugin build` 打包。Node 示例先按 [Node 开发指南](../../node/GUIDE.md) 装好开发依赖。把两份包装进浮屿并启用。两条菜单栏命令都叫 `open`，各自只管自己的插件。

| 菜单栏项目 | 清单 | 左键点一下 |
| --- | --- | --- |
| 计数 / Count | [Rust 插件](rust/Cargo.toml) | 打开 `counter` 弹窗。点[窗里的「加一」](rust/src/lib.rs)才计数。 |
| 便签 / Note | [Node 插件](node/package.json) | 打开 `note` 弹窗。点[窗内的按钮](node/src/index.ts)切换浇水提醒的完成状态。 |

## Rust 插件

在 `[package.metadata.fuyu]` 的 `points` 里声明弹窗。把 `mac_menu_anchor` 写在命令里，和 `view` 同级。两处都填自己的窗口 ID。下面只列相关字段。

```toml
[package.metadata.fuyu]
points = [
    { kind = "plugin-window/v1", id = "counter", title = { zh = "计数", en = "Count" }, window = "popup", width = 320, height = 240 },
]

[[package.metadata.fuyu.commands]]
id = "open"
title = { zh = "打开计数器", en = "Open counter" }
view = "counter"
mac_menu_anchor = "counter"

[package.metadata.fuyu.commands.mac_menu_item]
title = { zh = "计数", en = "Count" }
icon = "hash"
```

Rust 示例另有普通命令 `add`。给它设快捷键后按一下，会调用 `command` 加一，在岛上的 `total` 页显示次数。它和弹窗共用计数值。

## Node 插件

在 `package.json` 的 `fuyu` 里声明。弹窗不要再写 `"at": "pointer"`，否则仍按鼠标定位。

```json
{
  "fuyu": {
    "runtime": "node",
    "points": [{
      "kind": "plugin-window/v1", "id": "note",
      "title": { "zh": "便签", "en": "Note" },
      "window": "popup", "width": 300, "height": 240
    }],
    "commands": [{
      "id": "open", "title": { "zh": "打开便签", "en": "Open note" },
      "view": "note", "mac_menu_anchor": "note",
      "mac_menu_item": { "title": { "zh": "便签", "en": "Note" } }
    }]
  }
}
```

## 哪次点击会定位

- `mac_menu_item` 只收下表的字段。每个插件只显示第一条有效声明。省略它就没有独立项目。菜单栏位置和空间由 macOS 管，标题和模板图标随外观变化。
- `mac_menu_anchor` 可选。删掉这一个字段就恢复原来的开窗位置。旧宿主不认识它时，仍能读原来的 `mac_menu_item`。Windows 忽略这两个字段。`in_tray` 独立控制浮屿的托盘菜单，隐藏主图标也不影响独立项目。
- 左键在同一项目上按下和松开，浮屿核对项目实例、插件和命令。右键、Control 点击、已停用或换包前的旧点击都不开窗。
- 浮屿按 `view` 和用户在 `view_setting` 中的选择找到窗口。只有选中本插件声明的同名 `popup` 才用这次坐标。指向别的窗口就按那扇窗口的规则打开。直接开窗不再调用 `command`，也不用插件主动调开窗接口。
- 只定位新开的默认实例。再点一次按原规则收起。用户钉住的位置、隐藏后恢复的实例、明确的 `at`、`at_setting` 或固定坐标 `x`、`y` 都保留。普通命令、快捷键、托盘菜单和插件随后自己开的窗口拿不到这次定位。贴边窗、侧预览和任务栏条也不用它。

| `mac_menu_item` 字段 | 写法 |
| --- | --- |
| `title` | 必填。写 `zh` 和 `en` 两个单行短标题，每个 1 到 12 个字符。 |
| `tooltip` | 可选。写 `zh` 和 `en`，省略时用命令标题。最多显示 120 个字符。 |
| `icon` | 可选。填浮屿内置的图标名，例如 `hash`。找不到图标就只显示文字。这里不读插件的图片文件。 |

## 坐标和大小

Mac 上以主屏左上角为原点，向下为正，单位是点。左边和上方的副屏可以有负坐标。浮屿在松开时取项目窗口的实际区域，核对事件的像素尺寸和窗口倍率。插件不用处理 Retina 倍率，也收不到项目矩形。

弹窗按项目的水平中心对齐，距项目下沿、工作区上沿和刘海下沿中最低的一条线 4 点。自动隐藏菜单栏时也给刚露出的项目留位置。靠边时向内挪。宽高取宿主创建窗口时的尺寸，默认 380 × 559，每边先限制在 240 到 900 点，空间不足再缩到放得下。读不到有效区域或找不到对应屏幕时，沿用普通弹窗的鼠标定位。

## Mac 真机核对

1. 同时启用两份示例，点计数后立刻把鼠标移到另一屏。计数窗应留在计数项下方。再点收起。点便签不能改次数。右键和 Control 点击都不触发，主图标和托盘菜单照常工作。
2. 换成不同倍率、放在主屏左边或上方的副屏，试菜单栏自动隐藏、刘海屏和最靠边的项目。窗口应留在项目所在屏幕的可用范围内。
3. 拖动弹窗并钉住，关掉重开，检查钉住的位置。取消钉住后关掉，改用快捷键打开同一窗口，检查没有沿用菜单栏坐标。
4. 切换中英文，确认项目改名后仍指向原插件。按住项目时重装同版本或停用，再松开，旧点击应失效。卸载任一插件后另一个仍可用。退出浮屿时所有项目一起消失。
