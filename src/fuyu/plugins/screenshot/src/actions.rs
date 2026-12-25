use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_capture::actions::{
    Action, Actions, MAX_ACTIONS, MAX_MESSAGE, MAX_TITLE, Picture, Place, Ran, ScreenshotActions,
    ScreenshotActionsV1,
};
use fuyu_contracts_plugins::commands::Plugin as Installed;
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Cx, Failure, Handle};
use fuyu_system_capture::pick::{Button as PickButton, MAX_BUTTONS};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::history::{Entry, Reservation};
use crate::notice::CardInfo;
use crate::{Act, Screenshot, trigger};

pub const TMP_FOLDER: &str = "tmp";
const TIMER_PREFIX: &str = "run-";
const MAX_ICON: usize = 64;
const MAX_KEY: usize = 32;

const RESERVED_KEYS: &[&str] = &[
    "ctrl-s", "ctrl-c", "ctrl-z", "ctrl-y", "enter", "escape", "esc", "delete", "backspace", "f1", "?", "c", "m",
    "r", "e", "l", "a", "p", "h", "i", "x", "b", "s", "z", "n",
];

fn is_zero(value: &u64) -> bool {
    *value == 0
}

pub fn timer_id(run: u64) -> String {
    format!("{TIMER_PREFIX}{run}")
}

pub fn run_from_timer(id: &str) -> Option<u64> {
    id.strip_prefix(TIMER_PREFIX)?.parse().ok()
}

fn cut(text: &str, most: usize) -> String {
    let text = text.trim();
    text.char_indices().nth(most).map_or(text, |(at, _)| &text[..at]).to_owned()
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else { return false };
    id.len() <= 63
        && first.is_ascii_lowercase()
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

fn normalize_key(raw: &str) -> Option<String> {
    let key = raw.trim().to_ascii_lowercase().replace('+', "-");
    (!key.is_empty()).then_some(key)
}

fn clean_actions(actions: Vec<Action>) -> Result<Vec<Action>, Failure> {
    if actions.len() > MAX_ACTIONS {
        return Err(Failure::new(Failure::BAD_PARAMS, "too many actions"));
    }
    let mut seen = HashSet::new();
    let mut cleaned = Vec::with_capacity(actions.len());
    for action in actions {
        if !valid_id(&action.id) {
            return Err(Failure::new(Failure::BAD_PARAMS, "invalid action id"));
        }
        if !seen.insert(action.id.clone()) {
            return Err(Failure::new(Failure::BAD_PARAMS, "duplicate action id"));
        }
        let title = cut(&action.title, MAX_TITLE);
        if title.is_empty() {
            return Err(Failure::new(Failure::BAD_PARAMS, "action title is empty"));
        }
        let mut places = Vec::new();
        for place in action.places {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        cleaned.push(Action {
            id: action.id,
            title,
            icon: cut(&action.icon, MAX_ICON),
            order: action.order.clamp(-1000, 1000),
            places,
            key: cut(&action.key, MAX_KEY),
            reads_text: action.reads_text,
        });
    }
    Ok(cleaned)
}

#[derive(Clone, Debug)]
pub struct Offered {
    pub plugin: String,
    pub action: Action,
}

#[derive(Clone, Debug)]
pub struct RunSlot {
    pub run: u64,
    pub plugin: String,
    pub action: String,
    pub path: String,
    pub tmp_file: Option<String>,
    pub card: Option<CardInfo>,
}

#[derive(Debug)]
pub struct PreparedRun {
    pub run: u64,
    pub plugin: String,
    pub action: String,
    pub place: Place,
    pub key: (String, String, String),
    pub entry: Option<Entry>,
    pub tmp_file: Option<String>,
    pub card: Option<CardInfo>,
    pub picture: Result<Picture, Failure>,
    pub _guard: Option<Reservation>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Book {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub registered: BTreeMap<String, Vec<Action>>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub seen: BTreeSet<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub next_run: u64,
    #[serde(skip)]
    pub plugins: Option<BTreeMap<String, bool>>,
    #[serde(skip)]
    pub runs: BTreeMap<u64, RunSlot>,
    #[serde(skip)]
    pub stamp: u64,
    #[serde(skip)]
    pub stamps: BTreeMap<String, u64>,
}

impl Book {
    pub fn alloc_run(&mut self) -> u64 {
        self.next_run += 1;
        self.next_run
    }

    pub fn next_stamp(&mut self) -> u64 {
        self.stamp += 1;
        self.stamp
    }

    pub fn is_on(&self, plugin: &str) -> bool {
        self.plugins.as_ref().is_none_or(|plugins| plugins.get(plugin) == Some(&true))
    }

    pub fn has_any_live(&self) -> bool {
        self.registered.iter().any(|(plugin, list)| self.is_on(plugin) && !list.is_empty())
    }

    pub fn for_place(&self, place: Place) -> Vec<Offered> {
        let mut out: Vec<Offered> = self
            .registered
            .iter()
            .filter(|(plugin, _)| self.is_on(plugin))
            .flat_map(|(plugin, actions)| {
                actions
                    .iter()
                    .filter(move |action| action.places.contains(&place))
                    .map(move |action| Offered { plugin: plugin.clone(), action: action.clone() })
            })
            .collect();
        out.sort_by(|a, b| {
            a.action
                .order
                .cmp(&b.action.order)
                .then_with(|| a.plugin.cmp(&b.plugin))
                .then_with(|| a.action.id.cmp(&b.action.id))
        });
        out
    }

    pub fn find_live(&self, plugin: &str, id: &str, place: Place) -> Option<Action> {
        if !self.is_on(plugin) {
            return None;
        }
        self.registered.get(plugin)?.iter().find(|action| action.id == id && action.places.contains(&place)).cloned()
    }
}

#[derive(Clone, Default)]
pub struct SharedBook(Arc<Mutex<Book>>);

impl SharedBook {
    pub fn lock(&self) -> MutexGuard<'_, Book> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_empty(&self) -> bool {
        let book = self.lock();
        book.registered.is_empty() && book.seen.is_empty() && book.next_run == 0
    }
}

impl Serialize for SharedBook {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.lock().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedBook {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(Arc::new(Mutex::new(Book::deserialize(deserializer)?))))
    }
}

pub struct ActionsServer {
    pub book: SharedBook,
    pub handle: Handle<Act>,
}

fn owner(caller: &Caller) -> Result<String, Failure> {
    caller.plugin().map(str::to_owned).ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "only a plugin may call this"))
}

impl ScreenshotActions for ActionsServer {
    fn set(&self, caller: Caller, request: Actions) -> BoxFuture<'_, Result<(), Failure>> {
        let result = owner(&caller).and_then(|plugin| {
            let cleaned = clean_actions(request.actions)?;
            let mut book = self.book.lock();
            let stamp = book.next_stamp();
            if cleaned.is_empty() {
                book.registered.remove(&plugin);
                book.stamps.remove(&plugin);
            } else {
                book.registered.insert(plugin.clone(), cleaned);
                book.stamps.insert(plugin.clone(), stamp);
                book.seen.insert(plugin);
            }
            drop(book);
            self.handle.post(Act::ActionsChanged);
            Ok(())
        });
        Box::pin(std::future::ready(result))
    }

    fn ran(&self, caller: Caller, request: Ran) -> BoxFuture<'_, Result<bool, Failure>> {
        let result = owner(&caller).map(|plugin| {
            let mut book = self.book.lock();
            let matches = book.runs.get(&request.run).is_some_and(|slot| slot.plugin == plugin);
            if !matches {
                return false;
            }
            let Some(slot) = book.runs.remove(&request.run) else { return false };
            drop(book);
            let problem = request.problem.map(|text| cut(&text, MAX_MESSAGE)).filter(|text| !text.is_empty());
            let message = cut(&request.message, MAX_MESSAGE);
            self.handle.post(Act::ActionRan(Box::new(slot), problem, message));
            true
        });
        Box::pin(std::future::ready(result))
    }
}

impl Screenshot {
    pub(crate) fn start_actions(&mut self, cx: &mut Cx<Act>) {
        let server = ActionsServer { book: self.actions.clone(), handle: cx.handle() };
        cx.provide::<ScreenshotActionsV1>(Arc::new(server));
        if self.actions.lock().registered.is_empty() {
            cx.publish(ScreenshotActionsV1::wanted(), &());
            self.asked_wanted = true;
        }
        self.sweep_tmp(cx);
    }

    pub(crate) fn toolbar_extras(&self, built_in: usize) -> Vec<PickButton> {
        let mut used: BTreeSet<String> = RESERVED_KEYS.iter().map(|key| (*key).to_owned()).collect();
        self.actions
            .lock()
            .for_place(Place::Toolbar)
            .into_iter()
            .take(MAX_BUTTONS.saturating_sub(built_in))
            .map(|offered| {
                let key = normalize_key(&offered.action.key).filter(|key| used.insert(key.clone()));
                PickButton {
                    id: format!("{}/{}", offered.plugin, offered.action.id),
                    icon: offered.action.icon,
                    name: offered.action.title,
                    key,
                }
            })
            .collect()
    }

    pub(crate) fn told_plugins(&mut self, asked_stamp: u64, result: Result<Vec<Installed>, Failure>, cx: &mut Cx<Act>) {
        let asked_on_start = std::mem::take(&mut self.asked_wanted);
        let Ok(plugins) = result else { return };
        if plugins.is_empty() {
            self.actions.lock().plugins = None;
            return;
        }
        let (new_open, stopped) = {
            let mut book = self.actions.lock();
            let map: BTreeMap<String, bool> = plugins.into_iter().map(|one| (one.id, one.on)).collect();
            let gone: Vec<String> = book
                .registered
                .keys()
                .filter(|id| !map.contains_key(*id) && book.stamps.get(*id).copied().unwrap_or(0) <= asked_stamp)
                .cloned()
                .collect();
            for id in gone {
                book.registered.remove(&id);
                book.stamps.remove(&id);
            }
            book.seen.retain(|id| map.contains_key(id));
            let mut new_open = false;
            for (id, on) in &map {
                if *on && id != trigger::PLUGIN && book.seen.insert(id.clone()) {
                    new_open = true;
                }
            }
            let stopped_ids: Vec<u64> = book
                .runs
                .iter()
                .filter(|(_, slot)| map.get(&slot.plugin) != Some(&true))
                .map(|(run, _)| *run)
                .collect();
            let stopped: Vec<RunSlot> = stopped_ids.into_iter().filter_map(|run| book.runs.remove(&run)).collect();
            book.plugins = Some(map);
            (new_open, stopped)
        };
        if new_open && !asked_on_start {
            cx.publish(ScreenshotActionsV1::wanted(), &());
        }
        if stopped.is_empty() {
            self.refresh_card_buttons(cx);
        } else {
            for slot in stopped {
                Self::cancel_run_timer(slot.run, cx);
                Self::remove_tmp(slot.tmp_file, cx);
                let message = cx.t("notice.actionFailed").to_owned();
                self.show_action_problem(message, slot.card, cx);
            }
        }
    }
}
