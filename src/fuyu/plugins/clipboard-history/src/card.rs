use fuyu_contracts_clipboard::Kind;
use fuyu_plugin::view::{Banner, IconSource, Tone, Trail};
use fuyu_plugin::Cx;
use fuyu_system_input::paste::Pasted;

use crate::book::Book;
use crate::item::{Item, file_name, head};
use crate::paste::Put;
use crate::{Act, CARD};

const CARD_BYTES: usize = 120;
const BLOCKED_SECONDS: u32 = 8;

pub fn hide(cx: &mut Cx<Act>) {
    cx.hide_trail(CARD);
    cx.hide_banner(CARD);
}

fn show(book: &Book, text: String, tone: Tone, seconds: u32, cx: &mut Cx<Act>) {
    if seconds == 0 {
        return;
    }
    if book.rules.card_by_pointer {
        let banner = Banner::new()
            .with_icon(Some(IconSource::Name("clipboard".to_owned())))
            .with_title(text)
            .with_tone(tone)
            .with_ttl_ms(u64::from(seconds) * 1000)
            .with_near_pointer(true);
        cx.hide_trail(CARD);
        cx.banner(CARD, &banner);
        return;
    }
    cx.hide_banner(CARD);
    let trail = Trail::new()
        .with_icon(Some(IconSource::Name("clipboard".to_owned())))
        .with_text(text)
        .with_tone(tone)
        .with_name(cx.t("card.name").to_owned())
        .with_ttl_ms(u64::from(seconds) * 1000);
    cx.trail(CARD, &trail);
}

pub fn recorded(book: &Book, id: &str, cx: &mut Cx<Act>) {
    let preview = book.find(id).map(|item| head(&item.preview, CARD_BYTES).to_owned()).unwrap_or_default();
    let shown = if book.rules.card_content { preview } else { cx.t("card.copiedOne").to_owned() };
    show(book, shown, Tone::default(), book.rules.card_seconds, cx);
}

fn words(item: &Item, pasted: bool, content: bool, cx: &Cx<Act>) -> String {
    let say = |copied: &'static str, sent: &'static str| if pasted { sent } else { copied };
    match item.kind {
        _ if !content => cx.t(say("card.copiedOne", "card.pastedOne")).to_owned(),
        _ if item.masked => cx.t(say("card.copiedMasked", "card.pastedMasked")).to_owned(),
        Kind::Image => cx.t(say("card.copiedImage", "card.pastedImage")).to_owned(),
        Kind::Files => {
            let files = item.files.as_deref().unwrap_or_default();
            let name = files.first().map(|path| file_name(path)).unwrap_or_default();
            let key = match files.len() {
                0 | 1 => say("card.copiedFiles", "card.pastedFiles"),
                _ => say("card.copiedMoreFiles", "card.pastedMoreFiles"),
            };
            cx.tf(key, &[("name", &name), ("n", &files.len())])
        }
        Kind::Text => {
            let key = say("card.copied", "card.pasted");
            cx.tf(key, &[("summary", &head(&item.preview, CARD_BYTES))])
        }
        _ => String::new(),
    }
}

pub fn copied(book: &Book, put: &Put, cx: &mut Cx<Act>) {
    let Some(item) = book.find(&put.id) else {
        return;
    };
    let seconds = book.rules.card_seconds;
    let blocked = match &put.pasted {
        Some(Ok(Pasted::Elevated)) => Some("card.elevated"),
        Some(Ok(Pasted::Unpermitted)) => Some("card.unpermitted"),
        Some(Ok(Pasted::NoTarget)) if put.enter => Some("card.unfinished"),
        Some(Ok(Pasted::NoTarget)) => Some("card.noTarget"),
        Some(Err(failure)) => {
            eprintln!("the paste could not be asked for: {}", failure.code);
            Some("card.failed")
        }
        Some(Ok(Pasted::Sent)) | None => None,
        _ => Some("card.failed"),
    };
    match blocked {
        Some(key) => show(book, cx.t(key).to_owned(), Tone::Warn, seconds.max(BLOCKED_SECONDS), cx),
        None => {
            let pasted = matches!(put.pasted, Some(Ok(Pasted::Sent)));
            show(book, words(item, pasted, book.rules.card_content, cx), Tone::default(), seconds, cx);
        }
    }
}
