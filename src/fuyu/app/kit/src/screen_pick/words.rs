use crate::{image_annotate::step_keys, words::{Lang, Word}};

pub fn copied(color: &str, lang: Lang) -> String {
    format!("{} {color}", Word::PickColorCopied.text(lang))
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
