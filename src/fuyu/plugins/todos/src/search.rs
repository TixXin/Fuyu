use std::collections::BTreeMap;

use fuyu_contracts_search::source::{Change, Item, Items, MAX_ITEMS, Ran, Run, STALE, SearchSourceV1, Source};
use fuyu_plugin::{Cx, Env, Failure};

use crate::book::Book;
use crate::item::{Todo, units};
use crate::{Act, PAGE, Tab, Todos, lock};

pub const ME: &str = "@fuyu/todos";
pub const SOURCE: &str = "todos";

const TITLE_MOST: usize = 200;
const SUBTITLE_MOST: usize = 300;
const ORDER: i32 = 60;

#[derive(Debug, Default)]
pub struct Told {
    mark: String,
    items: BTreeMap<String, Item>,
}

fn entry(todo: &Todo, subtitle: &[Option<String>], icon: &str) -> Item {
    let mut item = Item::new(&todo.id, units(&todo.title, TITLE_MOST));
    let parts: Vec<&str> = subtitle.iter().flatten().map(String::as_str).collect();
    item.subtitle = units(&parts.join(" · "), SUBTITLE_MOST);
    item.icon = icon.into();
    item
}

fn items(book: &Book, env: &Env) -> Vec<Item> {
    let open = book.live.iter().filter(|todo| !todo.completed).map(|todo| {
        let due = todo.deadline.as_ref().map(|date| env.tf("search.due", &[("date", date)]));
        entry(todo, &[todo.project.clone(), due], "list-todo")
    });
    let later = book.later.iter().map(|todo| {
        let planned = todo.planned.as_ref().map(|date| env.tf("search.planned", &[("date", date)]));
        entry(todo, &[planned, todo.project.clone()], "calendar")
    });
    open.chain(later).take(MAX_ITEMS).collect()
}

fn mark(items: &[Item]) -> String {
    let text = serde_json::to_string(items).unwrap_or_default();
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("{}-{hash:016x}", items.len())
}

impl Todos {
    pub(crate) fn index(&mut self, cx: &mut Cx<Act>) {
        if !self.ready() {
            return;
        }
        let items = items(&lock(&self.core).book, cx);
        let mark = mark(&items);
        if self.told.as_ref().is_some_and(|told| told.mark == mark) {
            return;
        }
        let known: BTreeMap<String, Item> = items.iter().map(|item| (item.id.clone(), item.clone())).collect();
        let search = cx.service::<SearchSourceV1>();
        if let Some(before) = self.told.take() {
            let put = items.into_iter().filter(|item| before.items.get(&item.id) != Some(item)).collect();
            let gone = before.items.into_keys().filter(|id| !known.contains_key(id)).collect();
            let change = Change { source: SOURCE.into(), was: before.mark, mark: mark.clone(), put, gone };
            cx.run(async move { search.change(Default::default(), change).await.map(drop) }, Act::Indexed);
        } else {
            let source = Source {
                id: SOURCE.into(),
                title: cx.t("search.title").to_owned(),
                icon: "list-todo".into(),
                order: ORDER,
                ..Source::default()
            };
            let list = Items { source: SOURCE.into(), mark: mark.clone(), items };
            let work = async move {
                if search.register(Default::default(), source).await?.mark != list.mark {
                    search.put(Default::default(), list).await?;
                }
                Ok(())
            };
            cx.run(work, Act::Indexed);
        }
        self.told = Some(Told { mark, items: known });
    }

    pub(crate) fn reindex(&mut self, cx: &mut Cx<Act>) {
        self.told = None;
        self.index(cx);
    }

    pub(crate) fn indexed(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        let Err(failure) = result else {
            return;
        };
        if failure.code == STALE {
            self.reindex(cx);
        } else {
            self.told = None;
        }
    }

    pub(crate) fn picked(&mut self, run: &Run, cx: &mut Cx<Act>) {
        let tab = {
            let core = lock(&self.core);
            core.book.find(&run.item).map(|_| if core.book.is_scheduled(&run.item) { Tab::Upcoming } else { Tab::Today })
        };
        let mut ran = Ran { run: run.run, ..Ran::default() };
        if let Some(tab) = tab {
            self.screen.tab = tab;
            self.screen.filter = None;
            self.screen.open = None;
            self.screen.review = None;
            ran.page = PAGE.into();
        } else {
            ran.problem = Some(cx.t("search.gone").to_owned());
        }
        let search = cx.service::<SearchSourceV1>();
        cx.send(async move { search.ran(Default::default(), ran).await.map(drop) });
    }
}
