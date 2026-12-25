use fuyu_contracts_search::source::{Id, Item, Items, MAX_ITEMS, Ran, Run, Source};
use fuyu_plugin::api::Caller;
use fuyu_plugin::Cx;

use crate::launch::{Origin, Start};
use crate::model::{Entry, key};
use crate::quick::is_program;
use crate::services::SearchSourceV1;
use crate::{Act, Launcher, PAGE, PLUGIN_ID};

pub const SOURCE: &str = "folders";
pub const INSTALLED: &str = "apps";
const ICON: &str = "app-window";
const ORDER: i32 = 11;
const ID_MOST: usize = 200;

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

fn id(entry: &Entry) -> String {
    if entry.path.chars().count() <= ID_MOST { entry.path.clone() } else { format!("{:016x}", hash(&key(&entry.path))) }
}

fn item(entry: &Entry) -> Item {
    let mut item = Item::new(id(entry), &entry.name);
    item.subtitle.clone_from(&entry.folder);
    item.icon = ICON.to_owned();
    item.same_as = entry.path.to_lowercase();
    item
}

impl Launcher {
    fn added_items(&self) -> Vec<Item> {
        let excluded = self.excluded_keys();
        self.catalog.extras().filter(|entry| !excluded.contains(&key(&entry.path))).take(MAX_ITEMS).map(item).collect()
    }

    fn installed_items(&self) -> Vec<Item> {
        let excluded = self.excluded_keys();
        let installed = self.catalog.entries.iter().filter(|entry| !entry.extra);
        let all = installed.clone().count();
        let left: Vec<Item> = installed.filter(|entry| !excluded.contains(&key(&entry.path))).map(item).collect();
        if left.len() == all || all > MAX_ITEMS { Vec::new() } else { left }
    }

    pub(crate) fn offers(&self) -> bool {
        !self.folders.is_empty() || !self.excluded.is_empty()
    }

    pub(crate) fn offer(&mut self, cx: &mut Cx<Act>) {
        if !self.catalog.loaded {
            return;
        }
        let items = self.added_items();
        let title = cx.t("search.title").to_owned();
        self.hand_over(SOURCE, title, items, cx);
        let items = self.installed_items();
        let title = cx.t("search.installed").to_owned();
        self.hand_over(INSTALLED, title, items, cx);
    }

    fn hand_over(&mut self, id: &'static str, title: String, items: Vec<Item>, cx: &mut Cx<Act>) {
        let known = self.offered.get(id);
        if items.is_empty() {
            if known.is_none_or(|mark| !mark.is_empty()) {
                self.offered.insert(id, String::new());
                let search = cx.service::<SearchSourceV1>();
                let work = async move { search.remove(Caller::default(), Id { id: id.into() }).await.map(drop) };
                cx.run(work, move |done| Act::Offered(id.into(), done));
            }
            return;
        }
        let text = serde_json::to_string(&items).unwrap_or_default();
        let mark = format!("{}-{:016x}", items.len(), hash(&text));
        if known == Some(&mark) {
            return;
        }
        self.offered.insert(id, mark.clone());
        let source = Source { id: id.into(), title, icon: ICON.into(), order: ORDER, ..Source::default() };
        let list = Items { source: id.into(), mark, items };
        let search = cx.service::<SearchSourceV1>();
        let work = async move {
            if search.register(Caller::default(), source).await?.mark != list.mark {
                search.put(Caller::default(), list).await?;
            }
            Ok(())
        };
        cx.run(work, move |done| Act::Offered(id.into(), done));
    }

    pub(crate) fn wanted(&mut self, cx: &mut Cx<Act>) {
        self.offered.clear();
        if self.catalog.loaded {
            self.offer(cx);
        } else if self.offers() && !self.catalog.asking {
            self.load(cx);
        }
    }

    pub(crate) fn picked(&mut self, run: Run, cx: &mut Cx<Act>) {
        if !run.is_for(PLUGIN_ID, SOURCE) && !run.is_for(PLUGIN_ID, INSTALLED) {
            return;
        }
        let excluded = self.excluded_keys();
        let found = self.catalog.entries.iter().find(|entry| id(entry) == run.item).map(|entry| entry.path.clone());
        let asleep = (self.offers() && !self.catalog.loaded && is_program(&run.item)).then(|| run.item.clone());
        let Some(path) = found.or(asleep).filter(|path| !excluded.contains(&key(path))) else {
            let problem = Some(cx.t("search.gone").to_owned());
            self.tell(Ran { run: run.run, problem, ..Ran::default() }, cx);
            return;
        };
        self.start_app(Start::App(path), Origin::Search(run.run), cx);
        if let Some(asking) = &mut self.screen.asking {
            asking.origin = Origin::Page;
            self.tell(Ran { run: run.run, page: PAGE.into(), ..Ran::default() }, cx);
        }
    }
}
