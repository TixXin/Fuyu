use super::mark::{Fill, Level, Tool};
use crate::words::Lang;

fn pick(lang: Lang, zh: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Zh => zh,
        Lang::En => en,
    }
}

pub fn tool(tool: Tool, lang: Lang) -> &'static str {
    let (zh, en) = match tool {
        Tool::Rect => ("矩形", "Rectangle"),
        Tool::Ellipse => ("椭圆", "Ellipse"),
        Tool::Line => ("直线", "Line"),
        Tool::Arrow => ("箭头", "Arrow"),
        Tool::Pen => ("画笔", "Pen"),
        Tool::Highlighter => ("荧光笔", "Highlighter"),
        Tool::Text => ("文字", "Text"),
        Tool::Mosaic => ("马赛克", "Mosaic"),
        Tool::Blur => ("模糊", "Blur"),
        Tool::Spotlight => ("聚光灯", "Spotlight"),
        Tool::Magnify => ("放大镜", "Magnifier"),
        Tool::Number => ("序号", "Number"),
    };
    pick(lang, zh, en)
}

pub fn keyed(made: Tool, lang: Lang) -> String {
    format!("{} ({})", tool(made, lang), made.letter().to_uppercase())
}

pub fn level(level: Level, lang: Lang) -> &'static str {
    match level {
        Level::Thin => pick(lang, "细", "Thin"),
        Level::Medium => pick(lang, "中", "Medium"),
        Level::Thick => pick(lang, "粗", "Thick"),
    }
}

pub fn fill(fill: Fill, lang: Lang) -> &'static str {
    match fill {
        Fill::None => pick(lang, "不填充", "No fill"),
        Fill::Soft => pick(lang, "半透明填充", "Soft fill"),
        Fill::Solid => pick(lang, "实心填充", "Solid fill"),
    }
}

pub fn color(color: u32, lang: Lang) -> String {
    format!("{} #{color:06X}", pick(lang, "颜色", "Colour"))
}

pub fn text_box(lang: Lang) -> &'static str {
    pick(lang, "文字加底色", "Text background")
}

pub fn delete(lang: Lang) -> &'static str {
    pick(lang, "删除标注", "Delete mark")
}

pub fn undo(lang: Lang) -> &'static str {
    pick(lang, "撤销 (Ctrl+Z)", "Undo (Ctrl+Z)")
}

pub fn redo(lang: Lang) -> &'static str {
    pick(lang, "重做 (Ctrl+Y)", "Redo (Ctrl+Y)")
}

pub fn done(lang: Lang) -> &'static str {
    pick(lang, "完成 (Enter)", "Done (Enter)")
}

pub fn cancel(lang: Lang) -> &'static str {
    pick(lang, "取消 (Esc)", "Cancel (Esc)")
}

pub fn toolbar(lang: Lang) -> &'static str {
    pick(lang, "标注工具", "Annotation tools")
}

pub fn again(lang: Lang) -> &'static str {
    pick(lang, "标注还没保存，再按一次 Esc 放弃", "Marks are not saved. Press Esc again to discard")
}

pub fn typing(lang: Lang) -> &'static str {
    pick(lang, "标注文字", "Mark text")
}

pub fn picture(lang: Lang) -> &'static str {
    pick(lang, "正在标注的图片", "Picture being marked up")
}
