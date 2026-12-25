use super::{keys, mark::{Fill, Level, Tool}};
use crate::words::{Lang, Word};

pub fn tool(tool: Tool, lang: Lang) -> &'static str {
    let word = match tool {
        Tool::Rect => Word::MarkRect,
        Tool::Ellipse => Word::MarkEllipse,
        Tool::Line => Word::MarkLine,
        Tool::Arrow => Word::MarkArrow,
        Tool::Pen => Word::MarkPen,
        Tool::Highlighter => Word::MarkHighlighter,
        Tool::Text => Word::MarkText,
        Tool::Mosaic => Word::MarkMosaic,
        Tool::Blur => Word::MarkBlur,
        Tool::Spotlight => Word::MarkSpotlight,
        Tool::Magnify => Word::MarkMagnify,
        Tool::Number => Word::MarkNumber,
    };
    word.text(lang)
}

fn with_key(word: Word, key: &str, lang: Lang) -> String {
    format!("{} ({key})", word.text(lang))
}

pub fn keyed(made: Tool, lang: Lang) -> String {
    format!("{} ({})", tool(made, lang), made.letter().to_uppercase())
}

pub fn level(level: Level, lang: Lang) -> &'static str {
    let word = match level {
        Level::Thin => Word::MarkThin,
        Level::Medium => Word::MarkMedium,
        Level::Thick => Word::MarkThick,
    };
    word.text(lang)
}

pub fn fill(fill: Fill, lang: Lang) -> &'static str {
    let word = match fill {
        Fill::None => Word::MarkNoFill,
        Fill::Soft => Word::MarkSoftFill,
        Fill::Solid => Word::MarkSolidFill,
    };
    word.text(lang)
}

pub fn color(color: u32, lang: Lang) -> String {
    format!("{} #{color:06X}", Word::MarkColor.text(lang))
}

pub fn text_box(lang: Lang) -> &'static str {
    Word::MarkTextBox.text(lang)
}

pub fn delete(lang: Lang) -> &'static str {
    Word::MarkDelete.text(lang)
}

pub fn undo(lang: Lang) -> String {
    with_key(Word::Undo, &keys::undo(), lang)
}

pub fn redo(lang: Lang) -> String {
    with_key(Word::MarkRedo, &keys::redo(), lang)
}

pub fn done(lang: Lang) -> String {
    with_key(Word::MarkDone, "Enter", lang)
}

pub fn cancel(lang: Lang) -> String {
    with_key(Word::MarkCancel, "Esc", lang)
}

pub fn toolbar(lang: Lang) -> &'static str {
    Word::MarkTools.text(lang)
}

pub fn again(lang: Lang) -> &'static str {
    Word::MarkUnsaved.text(lang)
}

pub fn typing(lang: Lang) -> &'static str {
    Word::MarkWriting.text(lang)
}

pub fn picture(lang: Lang) -> &'static str {
    Word::MarkPicture.text(lang)
}
