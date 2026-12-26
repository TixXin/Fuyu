use fuyu_api::{Command, Manifest, Point};
use serde_json::Value;

const ITEM: &str = "mac_menu_item";
const ANCHOR: &str = "mac_menu_anchor";

pub(super) fn check(manifest: &Manifest, errors: &mut Vec<String>) {
    if !manifest.systems.is_empty() && !manifest.systems.iter().any(|os| os == "macos") {
        return;
    }
    let mut first = None;
    for (index, command) in manifest.commands.iter().enumerate() {
        let anchor = command.extra.get(ANCHOR);
        let item = command.extra.get(ITEM);
        if item.is_none() && anchor.is_none() {
            continue;
        }
        let at = format!("命令 / command {:?} · commands[{index}]", command.id);
        let Some(item) = item else {
            eprintln!("提醒 / warning: {at}.{ANCHOR}: 没有菜单项，锚点无效。补 {ITEM} 或删掉锚点 / \
                no menu item to anchor to. Add {ITEM} or remove the anchor");
            continue;
        };
        let before = errors.len();
        if command.id.trim().is_empty() || command.id.chars().any(char::is_control) {
            errors.push(format!("{at}.id: 菜单项会被跳过。填非空且不含控制字符的命令名 / \
                menu item skipped. Use a nonblank command id without control characters"));
        }
        check_item(&format!("{at}.{ITEM}"), item, errors);
        if errors.len() == before {
            if let Some(previous) = first {
                eprintln!("提醒 / warning: {at}.{ITEM}: 只显示第一条有效声明。要显示这条，移到 {previous:?} 前面 / \
                    only the first valid item is shown. Move this command before {previous:?} to show it");
            } else {
                first = Some(command.id.as_str());
            }
        }
        if let Some(value) = anchor {
            check_anchor(&at, value, command, manifest, errors);
        }
    }
}

fn check_item(at: &str, item: &Value, errors: &mut Vec<String>) {
    let Some(fields) = item.as_object() else {
        errors.push(format!("{at}: 要写对象，把短标题放进 title.zh 和 title.en / expected an object with short labels in title.zh and title.en"));
        return;
    };
    let flat = !fields.contains_key("title") && (fields.contains_key("zh") || fields.contains_key("en"));
    for key in fields.keys() {
        match key.as_str() {
            "title" | "tooltip" | "icon" => {}
            "zh" | "en" if flat => {}
            "view" | "view_setting" | ANCHOR => errors.push(format!("{at}.{key}: 放错层了。移到命令里，和 {ITEM} 同级 / \
                misplaced field. Move it next to {ITEM} on the command")),
            _ => errors.push(format!("{at}.{}: 菜单项不认这个字段。只保留 title、tooltip、icon / \
                unknown menu item field. Keep only title, tooltip and icon", key.escape_debug())),
        }
    }
    if flat {
        errors.push(format!("{at}.title: zh 和 en 不能平铺。移到 title.zh 和 title.en / move the flat zh and en fields into title.zh and title.en"));
    } else if let Some(title) = fields.get("title") {
        check_words(at, "title", title, errors);
    } else {
        errors.push(format!("{at}.title: 缺短标题。补上 title.zh 和 title.en / missing short title. Add title.zh and title.en"));
    }
    if let Some(tooltip) = fields.get("tooltip") {
        check_words(at, "tooltip", tooltip, errors);
    }
    match fields.get("icon") {
        Some(Value::String(name)) if name.trim().is_empty() || name.contains(['/', '\\']) => {
            eprintln!("提醒 / warning: {at}.icon: 这里不读图片文件。填内置名如 \"hash\" 或省略 / \
                icon files are not loaded here. Use a built-in name like \"hash\" or omit icon");
        }
        None | Some(Value::Null | Value::String(_)) => {}
        Some(_) => errors.push(format!("{at}.icon: 图标名要写字符串，如 \"hash\"，也可以省略 / \
            expected a built-in icon name string like \"hash\", or omit icon")),
    }
}

fn check_words(at: &str, key: &str, value: &Value, errors: &mut Vec<String>) {
    let Some(words) = value.as_object() else {
        errors.push(format!("{at}.{key}: 要写含 zh 和 en 两个字符串的对象 / expected an object with zh and en strings"));
        return;
    };
    for lang in ["zh", "en"] {
        let field = format!("{at}.{key}.{lang}");
        let Some(word) = words.get(lang) else {
            errors.push(format!("{field}: 缺翻译。补上 {lang} 字符串 / missing translation. Add a {lang} string"));
            continue;
        };
        let Some(text) = word.as_str() else {
            errors.push(format!("{field}: 翻译要写字符串 / use a string for this translation"));
            continue;
        };
        if key == "tooltip" {
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
                eprintln!("提醒 / warning: {field}: 提示全空白或含控制字符，会显示短标题。改成单行文字 / \
                    blank text or control characters trigger the short title. Use one line of text");
            } else if trimmed.chars().count() > 120 {
                eprintln!("提醒 / warning: {field}: 只显示前 120 个字符。请缩短提示 / only the first 120 characters are shown. Shorten the tooltip");
            }
        } else if text.chars().any(char::is_control) {
            errors.push(format!("{field}: 短标题含控制字符。删掉换行、制表符等 / remove control characters such as newlines and tabs"));
        } else if text.trim().is_empty() {
            errors.push(format!("{field}: 短标题为空。填 1 到 12 个字符 / blank title. Use 1 to 12 characters"));
        } else if text.chars().count() > 12 {
            errors.push(format!("{field}: 短标题过长。连首尾空格最多 12 个字符 / title too long. Use at most 12 characters including outer spaces"));
        }
    }
}

fn check_anchor(at: &str, value: &Value, command: &Command, manifest: &Manifest, errors: &mut Vec<String>) {
    let field = format!("{at}.{ANCHOR}");
    let Some(id) = value.as_str() else {
        errors.push(format!("{field}: 锚点不是开关。填和 view 相同的弹窗 id 字符串，如 \"note\" / \
            use a popup id string matching view, such as \"note\", instead of a boolean"));
        return;
    };
    if id.is_empty() || id.contains('#') {
        errors.push(format!("{field}: 只定位默认实例。填非空窗口 id，去掉 # 和实例名 / \
            only the default instance can be anchored. Use a nonempty window id without # or an instance name"));
        return;
    }
    let mut targets = manifest.points.iter().enumerate().filter(|(_, point)| point.id == id);
    let Some((index, point)) = targets.next() else {
        errors.push(format!("{field}: 找不到 {id:?}。填本插件 points 中声明的弹窗 id / \
            {id:?} not found. Use a popup id declared in this plugin's points"));
        return;
    };
    if targets.next().is_some() {
        errors.push(format!("{field}: 多个接入点叫 {id:?}。给弹窗取唯一 id 并同步改 view 和锚点 / \
            ambiguous target {id:?}. Use a unique point id and update view and {ANCHOR}"));
        return;
    }
    if point.kind != Point::Window || point.extra.get("window").and_then(Value::as_str) != Some("popup") {
        errors.push(format!("{field}: points[{index}] {id:?} 不是弹窗。选 kind 为 plugin-window/v1 且 window 为 popup 的接入点 / \
            points[{index}] {id:?} is not a popup. Choose a plugin-window/v1 point with window = \"popup\""));
        return;
    }
    if point.extra.contains_key("edge") {
        errors.push(format!("{field}: points[{index}].edge 只给 small 用，popup 会被拒绝。删掉 edge / \
            points[{index}].edge requires a small window. Remove edge so the popup can open"));
    }
    let positions = ["at", "at_setting", "x", "y"].into_iter()
        .filter(|key| point.extra.contains_key(*key))
        .map(|key| format!("points[{index}].{key}")).collect::<Vec<_>>().join(", ");
    if !positions.is_empty() {
        eprintln!("提醒 / warning: {field}: {positions} 让点击走普通命令。要在菜单项下方定位请删掉这些字段 / \
            explicit placement forces normal dispatch. Remove these fields to anchor the popup");
    }
    let setting = command.extra.get("view_setting");
    if setting.is_some_and(|value| !value.is_string()) {
        eprintln!("提醒 / warning: {at}.view_setting: 设置键类型不对，只会看 view。填字符串或省略 / \
            invalid setting key. Only view will be used. Supply a string or omit view_setting");
    }
    if command.extra.get("view").and_then(Value::as_str) == Some(id) {
        return;
    }
    if setting.is_some_and(Value::is_string) {
        eprintln!("提醒 / warning: {field}: 只有 view_setting 选中 {id:?} 才可能定位。要默认选它，把 view 也填成 {id:?} / \
            anchoring depends on view_setting selecting {id:?}. Set view to {id:?} for the default");
    } else {
        eprintln!("提醒 / warning: {field}: view 没选中 {id:?}，点击走普通命令。把 view 也填成 {id:?} 或删掉锚点 / \
            view does not select {id:?}. Normal dispatch applies. Set view to {id:?} or remove the anchor");
    }
}
