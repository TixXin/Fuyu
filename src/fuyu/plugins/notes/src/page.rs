use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Button, Clock, List, Node, Row, button, column, empty, image, input, list, popover, row, row_item, text, textarea,
    time_text, toast, viewer,
};

use crate::book::{Book, MAX_CHARS, lock};
use crate::note::{Note, image_paths, sort, summary, without_images};
use crate::{Act, Notes, Open, Trouble};

pub const LIST: &str = "notes";
const PREVIEW_CHARS: usize = 160;
const SHOWN_WHEN_TOO_LONG: usize = 2_000;
const MOST_AT_ONCE: u32 = 20;
const THUMBNAIL: u32 = 64;
const LARGE: u32 = 320;

fn sorted(book: &Book, now: i64) -> Vec<&Note> {
    let mut notes: Vec<&Note> = book.notes.iter().collect();
    sort(&mut notes, now);
    notes
}

fn pin_button(env: &Env, note: &Note) -> Button {
    let (icon, name) = if note.pinned { ("pin-off", "editor.unpin") } else { ("pin", "editor.pin") };
    Button::icon_only(icon, env.t(name)).on(Act::Pin(note.id.clone()))
}

fn delete_button(env: &Env, id: &str) -> Button {
    Button::icon_only("trash-2", env.t("editor.delete")).on(Act::Delete(id.to_owned()))
}

fn item(env: &Env, book: &Book, note: &Note, now: i64) -> Row {
    let summary = summary(&note.content, note.title.as_deref());
    let images = env.tf("page.images", &[("n", &summary.images)]);
    let title = match summary.title.as_str() {
        "" if summary.images > 0 => env.tf("page.onlyImages", &[("n", &summary.images)]),
        "" => env.t("page.untitled").to_owned(),
        title => title.to_owned(),
    };
    let mut item = row_item(&note.id, title).on(Act::Open(note.id.clone()));
    item = match &note.daily_date {
        Some(date) if *date == book.today(now) => item.meta(text(env.t("page.dayToday")).dim()),
        Some(date) => item.meta(text(date).dim()),
        None => item.meta(time_text(Clock::Ago(u64::try_from(note.modified_at.min(now)).unwrap_or(0)))),
    };
    if summary.images > 0 && !summary.title.is_empty() {
        item = item.meta(text(images).dim());
    }
    if !summary.preview.is_empty() {
        let preview: String = summary.preview.chars().take(PREVIEW_CHARS).collect();
        item = item.extra(text(preview).dim().lines(1));
    }
    item.trail(pin_button(env, note)).trail(delete_button(env, &note.id))
}

pub fn rows(notes: &Notes, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let book = lock(&notes.book);
    let now = i64::try_from(env.now_ms()).unwrap_or(0);
    let from = usize::try_from(from).unwrap_or(usize::MAX);
    let count = usize::try_from(to).unwrap_or(usize::MAX).saturating_sub(from);
    sorted(&book, now).into_iter().skip(from).take(count).map(|note| item(env, &book, note, now)).collect()
}

fn table(env: &Env, book: &Book) -> List {
    let total = u32::try_from(book.notes.len()).unwrap_or(u32::MAX);
    let pinned = u32::try_from(book.notes.iter().filter(|note| note.pinned).count()).unwrap_or(u32::MAX);
    let mut table = list(LIST, total)
        .name(env.t("page.list"))
        .empty(empty(env.t("page.emptyTitle")).hint(env.t("page.emptyHint")));
    if pinned > 0 && pinned < total {
        table = table.group("pinned", env.t("page.pinned"), pinned).group("all", env.t("page.all"), total - pinned);
    }
    table
}

fn title_box(env: &Env, notes: &Notes, open: &Open, note: Option<&Note>, daily: Option<&str>) -> Vec<Node> {
    let mut field = input(format!("title-{}-{}", open.id, notes.titled), env.t("editor.title"))
        .value(note.and_then(|note| note.title.clone()).unwrap_or_default())
        .placeholder(env.t("editor.title"))
        .on(Act::Title { id: open.id.clone(), daily: daily.map(str::to_owned) });
    if note.is_some_and(|note| !without_images(&note.content).is_empty()) {
        let busy = notes.titling.as_ref() == Some(&open.id);
        let name = env.t(if busy { "editor.aiBusy" } else { "editor.aiTitle" });
        field = field.after(Button::icon_only("sparkles", name).busy(busy).on(Act::Suggest(open.id.clone())));
    }
    let mut parts: Vec<Node> = vec![field.into()];
    if let Some((id, problem)) = &notes.title_problem
        && *id == open.id
    {
        parts.push(text(env.t(problem)).dim().into());
    }
    parts
}

pub fn body_key(book: &Book, id: &str) -> String {
    format!("body-{id}-{}", book.revision(id))
}

fn pictures(env: &Env, book: &Book, id: &str, content: &str, removable: bool) -> Vec<Node> {
    let paths = image_paths(content).into_iter().enumerate();
    paths
        .map(|(number, path)| {
            let name = env.tf("editor.image", &[("n", &(number + 1))]);
            let mut parts: Vec<Node> = Vec::new();
            if let Some(asset) = book.shown_image(&path) {
                let small = image(asset.clone(), name.clone()).width(THUMBNAIL).tallest(THUMBNAIL);
                let large = viewer(asset, name.clone()).height(LARGE);
                parts.push(popover(name.clone(), small, large).centred().width(LARGE + LARGE / 2).into());
            }
            parts.push(text(name).grow().into());
            if removable {
                let remove = Act::RemovePicture { id: id.to_owned(), path };
                parts.push(Button::icon_only("x", env.t("editor.removeImage")).on(remove).into());
            }
            row(parts).key(format!("image-{number}")).into()
        })
        .collect()
}

fn editor(env: &Env, notes: &Notes, book: &Book, open: &Open, now: i64) -> Vec<Node> {
    let note = book.find(&open.id);
    let daily = note.map_or(open.daily.as_deref(), |note| note.daily_date.as_deref());
    let content = match (note, daily) {
        (Some(note), _) => note.content.clone(),
        (None, Some(date)) => book.starter_text(date).to_owned(),
        (None, None) => String::new(),
    };
    let header = match daily {
        Some(date) if date == book.today(now) => format!("{} · {date}", env.t("page.dayToday")),
        Some(date) => date.to_owned(),
        None => String::new(),
    };
    let mut bar = vec![
        button(env.t("editor.back")).icon("chevron-left").ghost().on(Act::Back).into(),
        text(header).dim().grow().into(),
    ];
    if let Some(note) = note {
        bar.push(Node::from(pin_button(env, note)));
        bar.push(Node::from(delete_button(env, &note.id)));
    }
    let mut parts: Vec<Node> = vec![row(bar).into()];
    if content.chars().count() > MAX_CHARS {
        let start: String = content.chars().take(SHOWN_WHEN_TOO_LONG).collect();
        parts.push(text(env.t("editor.tooLong")).dim().into());
        parts.push(text(start).into());
        parts.extend(pictures(env, book, &open.id, &content, false));
        return parts;
    }
    parts.extend(title_box(env, notes, open, note, daily));
    let seen = book.revision(&open.id);
    let hint = if daily.is_some() { "editor.placeholder" } else { "editor.plainPlaceholder" };
    parts.push(
        textarea(body_key(book, &open.id), env.t("editor.body"))
            .value(content.as_str())
            .placeholder(env.t(hint))
            .lines(8, 18)
            .autofocus()
            .max_chars(u32::try_from(MAX_CHARS).unwrap_or(u32::MAX))
            .on(Act::Body { id: open.id.clone(), daily: daily.map(str::to_owned), seen })
            .pictures(MOST_AT_ONCE)
            .on_pictures(Act::Pasted(Open { id: open.id.clone(), daily: daily.map(str::to_owned) }))
            .into(),
    );
    if notes.keeping > 0 {
        parts.push(text(env.t("editor.imageKeeping")).dim().into());
    }
    if let Some((id, problem)) = &notes.picture_problem
        && *id == open.id
    {
        parts.push(text(env.t(problem)).dim().into());
    }
    parts.extend(pictures(env, book, &open.id, &content, true));
    parts
}

pub fn page(notes: &Notes, env: &Env) -> Node {
    let book = lock(&notes.book);
    let now = i64::try_from(env.now_ms()).unwrap_or(0);
    if book.db.is_none() {
        let words = if notes.trouble == Some(Trouble::Read) { "page.unreadable" } else { "page.loading" };
        return column([Node::from(empty(env.t(words)))]).padded().into();
    }
    let mut parts: Vec<Node> = Vec::new();
    if let Some(file) = &notes.set_aside {
        parts.push(text(env.tf("page.setAside", &[("file", file)])).dim().into());
    }
    if notes.old_unread {
        parts.push(text(env.t("page.oldUnread")).dim().into());
    }
    if notes.trouble == Some(Trouble::Write) {
        let again = button(env.t("page.saveAgain")).on(Act::Save);
        parts.push(row([Node::from(text(env.t("page.unsaved")).dim().grow()), again.into()]).into());
    }
    match &notes.open {
        Some(open) => parts.extend(editor(env, notes, &book, open, now)),
        None => {
            let today = button(env.t("page.today")).icon("calendar-days").primary().on(Act::Today);
            let new = button(env.t("page.new")).icon("plus").on(Act::New);
            parts.push(row([today, new]).into());
            parts.push(table(env, &book).into());
        }
    }
    if let Some(removed) = &notes.removed {
        parts.push(
            toast(format!("removed-{}", removed.id), env.t("page.removed"))
                .undo(Act::Restore)
                .gone(Act::Forget)
                .into(),
        );
    }
    column(parts).padded().into()
}
