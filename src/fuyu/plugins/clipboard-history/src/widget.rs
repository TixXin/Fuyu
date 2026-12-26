use fuyu_contracts_island::{IslandV1, Open};
use fuyu_plugin::view::{Icon, List, Node, Radius, Size, Tone, column, icon, row_item, text};
use fuyu_plugin::{Cx, Env, Row};

use crate::book::lock;
use crate::item::Item;
use crate::page::{notice, picture, symbol, title};
use crate::{Act, History};

pub const WIDGET: &str = "recent";
pub const MORE: &str = "more";

const LIST: &str = "recent-items";
const ROW_TALL: u32 = 40;
const ROOM_TO_COUNT: usize = 3;
const THUMB: u32 = 20;

fn line(item: &Item, env: &Env) -> Row {
    let words = title(item, env);
    let lead: Node = match picture(item, &words) {
        Some(shown) => shown.width(THUMB).ratio(1.0).radius(Radius::Small).into(),
        None => Icon::of(symbol(item)).into(),
    };
    let mut made = row_item(item.id.clone(), words).lead(lead).on(Act::Copy(item.id.clone()));
    if item.missing || item.lost {
        made.title[0].tone = Tone::Dim;
    }
    made
}

pub fn open_page(cx: &mut Cx<Act>) {
    let island = cx.service::<IslandV1>();
    cx.send(async move { island.open(Default::default(), Open::new().with_page("main".to_owned())).await });
}

pub fn widget(history: &History, tall: u32, env: &Env) -> Node {
    let book = lock(&history.book);
    let mut blocks: Vec<Node> = history.screen.notice.iter().map(|shown| notice(shown, env)).collect();
    let room = usize::try_from(tall / ROW_TALL).unwrap_or(1).saturating_sub(blocks.len()).max(1);
    let counted = book.items.len() > room && room >= ROOM_TO_COUNT;
    let fit = book.items.len().min(room - usize::from(counted));
    let last = counted.then(|| {
        let more = book.items.len() - fit;
        let words = env.tf("widget.more", &[("n", &more)]);
        row_item(MORE, words).lead(icon("ellipsis")).on(Act::Page)
    });
    let rows = book.items.iter().take(fit).map(|item| line(item, env)).chain(last);
    let words = env.t(if !book.rules.enabled {
        "page.off"
    } else if book.loaded {
        "empty.all"
    } else {
        "empty.loading"
    });
    let nothing = text(words).dim().size(Size::S).lines(2);
    blocks.push(List::of(LIST, rows).name(env.t("page.list")).empty(nothing).into());
    column(blocks).gap(Size::Xs).into()
}
