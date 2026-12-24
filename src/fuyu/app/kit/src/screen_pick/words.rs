use crate::words::Lang;

fn pick(lang: Lang, zh: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Zh => zh,
        Lang::En => en,
    }
}

pub fn overlay(lang: Lang) -> &'static str {
    pick(lang, "屏幕选区", "Screen selection")
}

pub fn surface(lang: Lang) -> &'static str {
    pick(lang, "定住的屏幕画面", "Frozen screen")
}

pub fn select(lang: Lang) -> &'static str {
    pick(lang, "点一下窗口，或者拖一个框 · Esc 取消", "Click a window or drag a region · Esc cancels")
}

pub fn windows_only(lang: Lang) -> &'static str {
    pick(lang, "点一下要的窗口 · Esc 取消", "Click the window you want · Esc cancels")
}

pub fn quick(lang: Lang) -> &'static str {
    pick(lang, "拖一个框，松开就完成 · Esc 取消", "Drag a region and let go · Esc cancels")
}

pub fn size(lang: Lang) -> &'static str {
    pick(lang, "改选区大小", "Change the selection size")
}

pub fn copy_color(lang: Lang) -> &'static str {
    pick(lang, "C 复制颜色", "C copies the colour")
}

pub fn measure(lang: Lang) -> &'static str {
    pick(lang, "按住 M 量距离", "Hold M to measure")
}

pub fn copied(color: &str, lang: Lang) -> String {
    format!("{} {color}", pick(lang, "已复制颜色", "Colour copied"))
}

pub fn more(lang: Lang) -> &'static str {
    pick(lang, "更多", "More")
}

pub fn shortcuts(lang: Lang) -> &'static str {
    pick(lang, "快捷键", "Shortcuts")
}

pub fn rows(editing: bool, lang: Lang) -> Vec<(&'static str, &'static str)> {
    let mut rows = vec![
        (pick(lang, "拖动", "Drag"), pick(lang, "框选（Shift 正方形）", "Select (Shift for a square)")),
        (pick(lang, "单击", "Click"), pick(lang, "选窗口或控件", "Pick a window or control")),
        (pick(lang, "滚轮", "Wheel"), pick(lang, "换层级", "Change level")),
        ("C", pick(lang, "复制颜色", "Copy the colour")),
        ("M", pick(lang, "按住量距离", "Hold to measure")),
    ];
    if editing {
        rows.extend([
            ("Enter", pick(lang, "完成", "Done")),
            ("Ctrl+Z / Y", pick(lang, "撤销和重做", "Undo and redo")),
            ("Delete", pick(lang, "删除选中的标注", "Delete the picked mark")),
            ("R E L A P H I X B S Z N", pick(lang, "标注工具", "Annotation tools")),
        ]);
    }
    rows.extend([("Esc", pick(lang, "取消", "Cancel")), ("?", pick(lang, "收起这张卡片", "Hide this card"))]);
    rows
}
