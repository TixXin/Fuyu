pub(super) const HELP: &str = r#"点 Mac 菜单栏项目打开弹窗 / Open a popup below a Mac menu bar item
把条目合进已有数组。命令的 view 和 mac_menu_anchor 都填同一个弹窗 id。这个 id 在本插件所有接入点里要唯一。
Merge entries into existing arrays. Set view and mac_menu_anchor to the same unique popup id in this plugin.

Rust 插件 / Cargo.toml
[package.metadata.fuyu]
points = [{ kind = "plugin-window/v1", id = "counter", window = "popup", title = { zh = "计数", en = "Count" } }]

[[package.metadata.fuyu.commands]]
id = "open"
title = { zh = "打开计数器", en = "Open counter" }
view = "counter"
mac_menu_anchor = "counter"

[package.metadata.fuyu.commands.mac_menu_item]
title = { zh = "计数", en = "Count" }
tooltip = { zh = "查看次数", en = "Show count" }
icon = "hash"

Node 插件 / package.json
{
  "fuyu": {
    "runtime": "node",
    "points": [{
      "kind": "plugin-window/v1", "id": "note", "window": "popup",
      "title": { "zh": "便签", "en": "Note" }
    }],
    "commands": [{
      "id": "open", "title": { "zh": "打开便签", "en": "Open note" },
      "view": "note", "mac_menu_anchor": "note",
      "mac_menu_item": {
        "title": { "zh": "便签", "en": "Note" },
        "tooltip": { "zh": "查看提醒", "en": "Show reminder" },
        "icon": "hash"
      }
    }]
  }
}

mac_menu_item 只收 title、tooltip、icon。短标题中英文各 1–12 个字符，首尾空格也算。不能全空白或含控制字符。
Only title, tooltip and icon go in mac_menu_item. Use 1–12 characters each for title.zh and title.en, including spaces. Blank titles and control characters are invalid.
tooltip 可省，默认用命令标题。写时补齐两种语言。去掉首尾空白后，空串或含控制字符就用短标题。最多显示 120 个字符。
Supply both tooltip languages or omit tooltip to use the command title. Empty text or controls after trimming trigger the short title. Fuyu shows up to 120 characters.
icon 可省，填内置图标名。找不到只显示文字。每插件按命令顺序只显示第一条有效声明。
Use a built-in icon name or omit icon. Missing icons leave text only. Fuyu shows the first valid item per plugin in command order.

同一项上左键按下再松开才触发。右键和 Control 点击无效。快捷键、托盘和插件自行开窗都不用这次坐标。
Press and release the left button on the same item. Right-clicks and Control-clicks do nothing. Shortcuts, tray actions and API calls get no item position.
view_setting 选到已有接入点时优先，否则看 view。省略锚点或选中别处时走普通命令。选中窗口就直接开关窗口，没选中窗口才调 command。
An existing point chosen via view_setting overrides view. A missing or unmatched anchor uses normal dispatch. Fuyu handles windows directly and calls command only for other targets.
只定位新建的默认 popup。锚点用字符串，不带 #。目标写了 at、at_setting、x、y 或 edge 就不用菜单栏定位。edge 只给 small 用。
Only a new default popup can be anchored. Use a string id without #. Any of at, at_setting, x, y or edge disables anchoring. Only small windows support edge.
按松开时的项目矩形选屏。点副屏上的项目，弹窗也在副屏。拿不到矩形或匹配不到屏幕时按鼠标定位。钉住的位置优先。
Fuyu uses the item's display at release, including secondary displays. It falls back to the pointer if the bounds or display are unavailable. Saved pins take priority.
已有窗口不挪到菜单下，隐藏后恢复也一样。再点通常收起，点穿时先恢复点击。
Fuyu keeps existing or hidden windows in their usual position. Another click normally closes the popup. If click-through is on, the first click turns it off.
菜单点击没有开窗回执。目标失效时可能直接忽略，其他拒绝由宿主记录并退回。别依赖插件收到失败通知。
Menu clicks have no open result. Fuyu may ignore stale targets and logs other refusals. Plugins cannot rely on a failure callback.
Windows 忽略 mac_menu_item 和 mac_menu_anchor。保留普通命令，可另加 in_tray。 / Windows ignores both Mac fields. Keep a regular command and optionally set in_tray.
检查 / Check: fuyu plugin check <dir>
完整示例 / Full examples: sdk/examples/menu-item"#;
