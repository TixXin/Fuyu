use crate::{image_annotate::step_keys, words::{Lang, Word}};

pub fn copied(color: &str, lang: Lang) -> String {
    format!("{} {color}", Word::PickColorCopied.text(lang))
}

pub fn length(pixels: u32, sideways: bool, lang: Lang) -> String {
    let pixels = grouped(pixels);
    match (lang, sideways) {
        (Lang::Zh, false) => format!("高 {pixels} px"),
        (Lang::Zh, true) => format!("宽 {pixels} px"),
        (Lang::En, false) => format!("{pixels} px tall"),
        (Lang::En, true) => format!("{pixels} px wide"),
    }
}

pub fn screens(count: u32, lang: Lang) -> String {
    match lang {
        Lang::Zh => format!("{count} 屏"),
        Lang::En if count == 1 => "1 screen".to_owned(),
        Lang::En => format!("{count} screens"),
    }
}

fn grouped(number: u32) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

pub fn rows(editing: bool, lang: Lang) -> Vec<(String, &'static str)> {
    let row = |keys: &str, does: Word| (keys.to_owned(), does.text(lang));
    let mut rows = vec![
        row(Word::PickDrag.text(lang), Word::PickDragDoes),
        row(Word::PickClick.text(lang), Word::PickClickDoes),
        row(Word::PickWheel.text(lang), Word::PickWheelDoes),
        row("C", Word::PickColorDoes),
        row("M", Word::PickMeasureDoes),
    ];
    if editing {
        rows.extend([
            row(Word::PickArrows.text(lang), Word::PickArrowsDoes),
            row("Enter", Word::MarkDone),
            row(&step_keys(), Word::PickUndoDoes),
            row("Delete", Word::PickDeleteDoes),
            row("R E L A P H I X B S Z N", Word::MarkTools),
        ]);
    }
    rows.extend([row("Esc", Word::MarkCancel), row("?", Word::PickHideDoes)]);
    rows
}
