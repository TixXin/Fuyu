use fuyu_contracts_search::source::{Item, Items, MAX_ITEMS, Ran, Run, SearchSourceV1, Source};
use fuyu_plugin::api::Caller;
use fuyu_plugin::Cx;

use crate::launch::{Origin, Start};
use crate::model::{Entry, key};
use crate::quick::is_program;
use crate::{Act, Launcher, PAGE, PLUGIN_ID};

pub const SOURCE: &str = "folders";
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
    fn offered_items(&self) -> Vec<Item> {
        let excluded = self.excluded_keys();
        self.catalog.extras().filter(|entry| !excluded.contains(&key(&entry.path))).take(MAX_ITEMS).map(item).collect()
    }

    pub(crate) fn offer(&mut self, cx: &mut Cx<Act>) {
        let items = self.offered_items();
        if self.offered.is_none() && items.is_empty() {
            return;
        }
        let text = serde_json::to_string(&items).unwrap_or_default();
        let mark = format!("{}-{:016x}", items.len(), hash(&text));
        if self.offered.as_ref() == Some(&mark) {
            return;
        }
        self.offered = Some(mark.clone());
        let source = Source {
            id: SOURCE.into(),
            title: cx.t("search.title").to_owned(),
            icon: ICON.into(),
            order: ORDER,
            ..Source::default()
        };
        let list = Items { source: SOURCE.into(), mark, items };
        let search = cx.service::<SearchSourceV1>();
        let work = async move {
            if search.register(Caller::default(), source).await?.mark != list.mark {
                search.put(Caller::default(), list).await?;
            }
            Ok(())
        };
        cx.run(work, Act::Offered);
    }

    pub(crate) fn wanted(&mut self, cx: &mut Cx<Act>) {
        self.offered = None;
        if !self.folders.is_empty() && !self.catalog.loaded && !self.catalog.asking {
            self.load(cx);
        } else {
            self.offer(cx);
        }
    }

    pub(crate) fn picked(&mut self, run: Run, cx: &mut Cx<Act>) {
        if !run.is_for(PLUGIN_ID, SOURCE) {
            return;
        }
        let excluded = self.excluded_keys();
        let found = self.catalog.extras().find(|entry| id(entry) == run.item).map(|entry| entry.path.clone());
        let asleep = (!self.folders.is_empty() && !self.catalog.loaded && is_program(&run.item)).then(|| run.item.clone());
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
