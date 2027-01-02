pub(super) const NICKNAMES: &[(&str, &[&str])] = &[
    ("general|at-login", &["开机启动", "开机自动启动", "开机自启", "自动启动", "启动项", "boot", "startup", "autostart"]),
    ("general|show-island", &["关掉岛", "灵动岛", "关闭岛", "关掉浮屿", "隐藏岛", "岛不见了", "找不到岛", "退出", "exit", "quit", "island is gone"]),
    ("general|language", &["中文", "英语", "汉语", "english", "chinese"]),
    ("text|look/font_scale", &["字体大小", "字大小", "大字", "字太小", "字太大", "变大", "变小", "太小", "太大", "放大", "缩小", "大小", "看不清", "zoom", "bigger", "smaller", "too small", "too big", "font size", "size"]),
    ("look-colors|look/shade", &["暗黑模式", "暗色", "黑色", "黑暗模式", "夜间模式", "深色模式", "浅色模式", "白色", "日间模式", "深浅模式", "外观模式", "保持深色", "dark mode", "light mode", "night mode"]),
    ("look", &["主题", "皮肤", "换肤", "配色", "样式", "风格", "预设", "换颜色", "好看", "theme", "skin", "style"]),
    ("text|look/font", &["换字体", "电脑上的字体", "typeface"]),
    ("look-material|look/idle_dim", &["自动变淡", "变淡", "淡出", "fade"]),
    ("look-material|look/island_opacity", &["透明一点", "半透明", "transparent", "transparency"]),
    ("look|look/fade", &["渐隐", "渐变", "面板渐隐", "淡出", "过渡透明", "gradient", "fade out"]),
    ("look|look/material", &["材质", "玻璃", "透明", "磨砂", "毛玻璃", "液态玻璃", "亚克力", "云母", "liquid glass", "glass", "blur", "acrylic", "mica"]),
    ("bar|island/bar_corner_radius", &["圆角", "弧度", "四个角", "胶囊圆角", "胶囊弧度", "圆一点", "方一点", "岛的圆角", "rounded", "corner", "capsule corners"]),
    ("panel|island/corner_radius", &["圆角", "弧度", "四个角", "圆一点", "方一点", "岛的圆角", "rounded", "corner"]),
    ("panel|island/corner_smoothing", &["圆角", "超椭圆", "连续曲率", "平滑圆角", "squircle", "smooth corner"]),
    ("home|island/shows_name", &["在岛上显示名字", "island name"]),
    ("motion|island/motion.reduced", &["动画太多", "关动画", "关掉动画", "动效", "卡顿", "耗电", "省电", "发热", "晕", "battery", "lag", "slow"]),
    ("motion", &["动画", "弹跳", "回弹", "animations"]),
    ("notices|notices/paused", &["免打扰", "勿扰", "静音", "别打扰", "关通知", "关掉提醒", "mute", "silent", "do not disturb", "dnd"]),
    ("notices|notices/mode", &["提示方式", "通知样式"]),
    ("notices", &["声音", "提示音", "弹窗", "推送", "消息", "sound", "popup"]),
    ("yielding|island/scenes.quiet_in_fullscreen", &["免打扰", "勿扰", "游戏模式", "演示", "投屏", "放映", "presentation", "gaming", "do not disturb"]),
    ("yielding", &["全屏", "黑名单", "白名单", "进程名", "正在运行的程序", "最近用过的应用", "blocklist", "exceptions"]),
    ("behavior|island/collapse", &["点岛外", "收起方式", "stay open"]),
    ("closing", &["按页面收起", "单独收起", "不自动收起", "这一页别收起", "一直开着", "keep open", "stay open"]),
    ("tuck", &["自动隐藏", "藏起来", "收起来", "贴边", "挡住", "挡着", "auto hide", "in the way"]),
    ("bar", &["岛的宽度", "岛的高度", "收起的岛"]),
    ("home|island/text_align", &["居中"]),
    ("place|island/screen", &["位置", "显示器", "哪个屏幕", "副屏", "外接屏", "monitor", "position", "display"]),
    ("gestures|island/gestures.double_click", &["双击", "手势", "double click", "gesture"]),
    ("gestures|island/gestures.middle_click", &["中键", "middle click"]),
    ("panel", &["展开面板", "面板大小", "面板太小", "展开大小", "panel size"]),
    ("home", &["图标", "排序", "顺序", "拖动", "组件顺序", "添加组件", "reorder", "order", "items"]),
    ("layout", &["排列", "显示在哪", "哪里显示", "arrange", "where"]),
    ("wings", &["侧边栏", "侧栏", "抽屉", "边栏", "sidebar", "drawer", "dock"]),
    ("desktop", &["小组件", "小部件", "挂件", "桌面小工具", "gadget"]),
    ("tray", &["托盘", "托盘图标", "菜单栏图标", "右下角", "状态栏", "右上角图标", "tray icon", "status bar"]),
    ("shortcuts", &["热键", "键位", "组合键", "按键", "置顶", "层级", "hotkey", "keybinding", "keyboard shortcut"]),
    ("gestures|island/swipe", &["触摸板", "触控板", "手势", "滑动", "trackpad", "gesture"]),
    ("gestures|mac/hover_haptic", &["触摸板", "震动", "振动", "vibration", "haptics"]),
    ("behavior|island/trigger", &["鼠标悬停", "自动弹出", "悬停预览", "误触", "老是弹出来", "keeps opening"]),
    ("network", &["vpn", "梯子", "翻墙", "连不上", "上网", "联网", "没网", "密码", "offline", "internet"]),
    ("backup", &["换电脑", "新电脑", "迁移", "导出", "导入", "还原", "同步", "重装", "备份", "new computer", "transfer", "migrate", "export", "import", "sync"]),
    ("trouble", &["崩溃", "闪退", "日志", "打不开", "没反应", "出错", "修复", "诊断", "安全模式", "不工作", "crash", "log", "broken", "not working", "repair"]),
    ("developer", &["写插件", "本地插件", "加载插件", "插件文件夹", "开发插件", "调试", "sideload", "local plugin", "load plugin", "debug", "dev mode"]),
    ("permissions", &["录屏", "辅助功能", "麦克风", "授权", "隐私", "privacy", "allow access", "microphone"]),
    ("providers", &["配对", "手机审批", "手机允许", "代答", "默认应用", "phone", "approve"]),
    ("about", &["官网", "反馈", "提意见", "报告问题", "升级", "更新", "检查更新", "源代码", "开源", "客服", "帮助", "website", "feedback", "upgrade", "check for updates", "github", "help"]),
    ("market", &["插件商店", "应用商店", "商店", "下载插件", "安装插件", "装插件", "扩展", "更多功能", "store", "extensions", "add-ons"]),
    ("plugin-list", &["卸载", "删除插件", "卸载插件", "关闭插件", "停用插件", "打开插件", "功能开关", "uninstall", "remove plugin", "turn off"]),
];

const RESETS: &[&str] = &["重置", "恢复默认", "恢复出厂", "初始化", "改回去", "改乱了", "还原设置", "默认设置", "reset", "factory", "defaults", "restore defaults"];

fn is_long(text: &str, latin: usize) -> bool {
    text.chars().count() >= if text.is_ascii() { latin } else { 2 }
}

fn means(query: &str, word: &str) -> bool {
    if query == word || is_long(query, 3) && word.starts_with(query) {
        return true;
    }
    if word.is_ascii() { format!(" {query} ").contains(&format!(" {word} ")) } else { is_long(word, 2) && query.contains(word) }
}

pub(super) fn targets(query: &str) -> impl Iterator<Item = &'static str> {
    let query = query.trim().to_lowercase();
    NICKNAMES.iter().filter(move |(_, words)| !query.is_empty() && words.iter().any(|word| means(&query, word))).map(|(target, _)| *target)
}

pub(in crate::fresh) fn asks_to_reset(query: &str) -> bool {
    let query = query.trim().to_lowercase();
    !query.is_empty() && RESETS.iter().any(|word| means(&query, word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyday_words_lead_somewhere() {
        for (query, target) in [
            ("开机启动", "general|at-login"), ("字体大小", "text|look/font_scale"), ("动画太多了", "motion|island/motion.reduced"),
            ("Dark Mode", "look-colors|look/shade"), ("vpn", "network"), ("换电脑", "backup"), ("sound", "notices"),
        ] {
            assert!(targets(query).any(|found| found == target), "{query}");
        }
        assert!(asks_to_reset("恢复默认") && asks_to_reset("factory reset"));
        assert!(!asks_to_reset("") && targets(" ").next().is_none());
    }

    #[test]
    fn a_short_word_inside_another_word_is_not_a_match() {
        assert!(!targets("border").any(|found| found == "home"));
        assert!(!targets("blog").any(|found| found == "trouble"));
    }
}
