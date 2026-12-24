use crate::words::{Lang, Word};

pub fn copied(color: &str, lang: Lang) -> String {
    format!("{} {color}", Word::PickColorCopied.text(lang))
}

pub fn rows(editing: bool, lang: Lang) -> Vec<(&'static str, &'static str)> {
    let text = |word: Word| word.text(lang);
    let mut rows = vec![
        (text(Word::PickDrag), text(Word::PickDragDoes)),
        (text(Word::PickClick), text(Word::PickClickDoes)),
        (text(Word::PickWheel), text(Word::PickWheelDoes)),
        ("C", text(Word::PickColorDoes)),
        ("M", text(Word::PickMeasureDoes)),
    ];
    if editing {
        rows.extend([
            ("Enter", text(Word::MarkDone)),
            ("Ctrl+Z / Y", text(Word::PickUndoDoes)),
            ("Delete", text(Word::PickDeleteDoes)),
            ("R E L A P H I X B S Z N", text(Word::MarkTools)),
        ]);
    }
    rows.extend([("Esc", text(Word::MarkCancel)), ("?", text(Word::PickHideDoes))]);
    rows
}
