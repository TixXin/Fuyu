use fuyu_contracts_clipboard::shelf::State;
use fuyu_plugin::view::{Button, Icon, IconSource, List, Node, Radius, Size, Tone, column, icon, image, row_item, text};
use fuyu_plugin::{Env, Row};

use crate::item::{Item, Thumb, extension};
use crate::page::notice;
use crate::work::thumb;
use crate::{Act, FileShelf};

pub const WIDGET: &str = "shelf";
pub const WIDGET_LIST: &str = "shelf-files";
pub const ALL: &str = "*";
pub const MORE: &str = "more";

const NARROW: u32 = 160;
const ROW_TALL: u32 = 40;
const ROOM_TO_COUNT: usize = 3;
const THUMB: u32 = 20;
const MAX_DRAG_BYTES: usize = 180 * 1024;

fn lead(item: &Item) -> Node {
    if item.thumb == Thumb::Made {
        return image(format!("data:{}", thumb(&item.id)), item.title()).width(THUMB).ratio(1.0).radius(Radius::Small).into();
    }
    let source = match extension(&item.path) {
        _ if item.folder => IconSource::Name("folder".to_owned()),
        Some(ending) => IconSource::FileType(ending),
        None => IconSource::Name("file".to_owned()),
    };
    let made = Icon::of(source);
    (if item.state == State::Present { made } else { made.tone(Tone::Dim) }).into()
}

fn line(item: &Item, env: &Env) -> Row {
    let mut made = row_item(item.id.clone(), item.title()).lead(lead(item)).on(Act::Page);
    if item.state != State::Present {
        made.title[0].tone = Tone::Dim;
        return made;
    }
    made.files([item.path.clone()])
        .button(Button::icon_only("external-link", env.t("action.open")).on(Act::Open))
        .button(Button::icon_only("folder-open", env.t("action.folder")).on(Act::Folder))
}

fn stack(items: &[Item], env: &Env) -> Row {
    let mut used = 0_usize;
    let there = items
        .iter()
        .filter(|item| item.state == State::Present)
        .map(|item| item.path.clone())
        .take_while(|path| {
            used = used.saturating_add(path.len());
            used <= MAX_DRAG_BYTES
        });
    let words = if items.len() == 1 {
        env.t("widget.one").to_owned()
    } else {
        env.tf("widget.count", &[("n", &items.len())])
    };
    row_item(ALL, words).files(there).on(Act::Page)
}

fn rows_in(tall: u32) -> usize {
    usize::try_from(tall / ROW_TALL).unwrap_or(1).max(1)
}

pub fn fits(items: usize, tall: u32) -> usize {
    let room = rows_in(tall);
    let counted = items > room && room >= ROOM_TO_COUNT;
    items.min(room - usize::from(counted))
}

pub fn widget(state: &FileShelf, wide: u32, tall: u32, env: &Env) -> Node {
    let shelf = state.shelf.lock();
    let mut blocks: Vec<Node> = state.screen.widget_notice.iter().map(|one| notice(one, env)).collect();
    let rows: Vec<Row> = if shelf.items.is_empty() {
        Vec::new()
    } else if wide < NARROW {
        vec![stack(&shelf.items, env)]
    } else {
        let tall = tall.saturating_sub(if blocks.is_empty() { 0 } else { ROW_TALL });
        let fit = fits(shelf.items.len(), tall);
        let more = shelf.items.len() - fit;
        let last = (more > 0 && rows_in(tall) >= ROOM_TO_COUNT).then(|| {
            let words = env.tf("widget.more", &[("n", &more)]);
            row_item(MORE, words).lead(icon("ellipsis")).on(Act::Page)
        });
        shelf.items.iter().take(fit).map(|item| line(item, env)).chain(last).collect()
    };
    let nothing = text(env.t("widget.empty")).dim().size(Size::S).lines(3);
    let table = List::of(WIDGET_LIST, rows).name(env.t("page.list")).takes(Act::Dropped).on_dragged(Act::Dragged).empty(nothing);
    blocks.push(table.into());
    column(blocks).gap(Size::Xs).into()
}
