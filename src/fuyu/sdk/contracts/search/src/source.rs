//! `search.source/v1`: how other plugins make their things findable. The search plugin provides it.
//!
//! A source works in one or both of two ways:
//!
//! - **It hands over a list.** [`SearchSource::put`] gives the whole list once, up to
//!   [`MAX_ITEMS`]; [`SearchSource::change`] gives what was added, edited and removed since. The
//!   search plugin keeps the list, also across restarts, spells the Chinese in it and matches it
//!   by itself: nobody asks the source while the user types. For apps, commands, todos, notes.
//! - **It is asked.** With [`Source::asks`] set it gets [`Asked::Look`] for what the user typed
//!   and answers with [`SearchSource::answer`]. For what is too large to hand over or is worked
//!   out from the text: files, sums. A newer text stops the question before it with
//!   [`Asked::Stop`].
//!
//! When the user picks a result its source gets [`Run`] and tells how it went with
//! [`SearchSource::ran`].
//!
//! The three events go to every plugin that watches them, so each names the plugin and source it
//! is for; check with [`Look::is_for`] and [`Run::is_for`]. They wake a plugin that has been put
//! away for being idle, as long as it watches them in its `start`. A plugin that only hands over
//! a list should not watch `asked`, or it is woken by every search.
//!
//! # Adding a source
//!
//! ```
//! use fuyu_contracts_search::source::{
//!     Answer, Asked, Asks, Found, Item, Items, Look, Ran, Run, SearchSourceV1, Source,
//! };
//! use fuyu_plugin::view::text;
//! use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface};
//! use serde::{Deserialize, Serialize};
//!
//! const ME: &str = "@me/snippets";
//! const SOURCE: &str = "snippets";
//!
//! #[derive(Default, Serialize, Deserialize)]
//! #[serde(default)]
//! struct Snippets {
//!     all: Vec<(String, String)>,
//! }
//!
//! #[derive(Serialize, Deserialize)]
//! enum Act {
//!     #[serde(skip)]
//!     HandOver,
//!     #[serde(skip)]
//!     Asked(Asked),
//!     #[serde(skip)]
//!     Run(Run),
//!     #[serde(skip)]
//!     Told(Result<(), Failure>),
//! }
//!
//! impl Snippets {
//!     fn hand_over(&self, cx: &mut Cx<Act>) {
//!         let source = Source::new(SOURCE.into(), "Snippets".into())
//!             .with_icon("scissors".into()).with_asks(Some(Asks::default()));
//!         let items = self.all.iter().map(|(id, title)| Item::new(id, title)).collect();
//!         let items = Items::new(SOURCE.into(), items);
//!         let search = cx.service::<SearchSourceV1>();
//!         let work = async move {
//!             search.register(Default::default(), source).await?;
//!             search.put(Default::default(), items).await?;
//!             Ok(())
//!         };
//!         cx.run(work, Act::Told);
//!     }
//!
//!     fn look(&self, look: &Look, cx: &mut Cx<Act>) {
//!         let hits = self.all.iter().filter(|(_, title)| title.contains(&look.text));
//!         let items = hits.map(|(id, title)| Found::new(Item::new(id, title), 0.6)).collect();
//!         let answer = Answer::new(look.query, SOURCE.into(), items);
//!         let search = cx.service::<SearchSourceV1>();
//!         cx.send(async move { search.answer(Default::default(), answer).await.map(drop) });
//!     }
//! }
//!
//! impl Plugin for Snippets {
//!     type Act = Act;
//!
//!     fn view(&self, _surface: &Surface, _env: &Env) -> Node {
//!         text("Snippets").into()
//!     }
//!
//!     fn start(&mut self, cx: &mut Cx<Act>) {
//!         cx.watch(SearchSourceV1::wanted(), (), |()| Act::HandOver);
//!         cx.watch(SearchSourceV1::asked(), (), Act::Asked);
//!         cx.watch(SearchSourceV1::run(), (), Act::Run);
//!         self.hand_over(cx);
//!     }
//!
//!     fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
//!         match act {
//!             Act::HandOver => self.hand_over(cx),
//!             Act::Asked(Asked::Look(look)) if look.is_for(ME, SOURCE) => self.look(&look, cx),
//!             Act::Run(run) if run.is_for(ME, SOURCE) => {
//!                 let known = self.all.iter().any(|(id, _)| *id == run.item);
//!                 let problem = (!known).then(|| "It is gone".to_owned());
//!                 let ran = Ran::new(run.run).with_problem(problem);
//!                 let search = cx.service::<SearchSourceV1>();
//!                 cx.send(async move { search.ran(Default::default(), ran).await.map(drop) });
//!             }
//!             Act::Told(Err(failure)) => eprintln!("search is not there: {failure}"),
//!             Act::Asked(_) | Act::Run(_) | Act::Told(Ok(())) => {}
//!         }
//!     }
//! }
//! # fn main() {}
//! ```
//!
//! The calls fail with `not-ready` while the search plugin is off or not installed. That is no
//! reason to stop: `wanted` comes when it needs the list.

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use fake::FakeSources;

/// The service name.
pub const SERVICE: &str = "search.source/v1";
/// The most items the list of one source keeps; the rest is left out.
pub const MAX_ITEMS: usize = 2_000;
/// The most items one [`Answer`] shows; the rest is left out.
pub const MAX_FOUND: usize = 20;
/// The most sources one plugin can have.
pub const MAX_SOURCES: usize = 8;
/// The most characters of what the user typed that a source gets to see.
pub const MAX_TEXT: usize = 500;
/// The most [`Item::words`]; the rest is left out.
pub const MAX_WORDS: usize = 16;
/// The most [`Item::actions`]; the rest is left out.
pub const MAX_ACTIONS: usize = 8;
/// How long a source has to answer when [`Asks::wait_ms`] is `0`.
pub const WAIT_MS: u32 = 800;
/// The longest a source can ask for to answer.
pub const MAX_WAIT_MS: u32 = 3_000;
/// How long a source has to report with [`SearchSource::ran`].
pub const RUN_MS: u32 = 10_000;
/// The failure code of [`SearchSource::change`] when [`Change::was`] is not the list that is
/// kept: put the whole list.
pub const STALE: &str = "stale";

/// One source of the calling plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Source {
    /// Lower case letters, digits, `.`, `_` and `-`, at most 63. One plugin's ids do not clash
    /// with another's.
    pub id: String,
    /// What it is called, in the user's language: "Todos". Shown beside its results.
    pub title: String,
    /// The icon of items that have none, see [`Item::icon`].
    #[serde(default)]
    pub icon: String,
    /// Typing this word and a space searches this source only: 1 to 12 lower case letters and
    /// digits, or empty. The first source that takes a word has it.
    #[serde(default)]
    pub keyword: String,
    /// Decides between results that match equally well; smaller comes first, `-1000` to `1000`.
    #[serde(default = "source_order")]
    pub order: i32,
    /// Set when the source answers questions.
    pub asks: Option<Asks>,
    /// What can be done with an item that has no [`Item::actions`] of its own.
    #[serde(default)]
    pub actions: Vec<Action>,
}

impl Source {
    pub fn new(id: String, title: String) -> Self {
        Self { id, title, ..Self::default() }
    }
}

fuyu_api::setters!(Source {
    with_icon => icon: String,
    with_keyword => keyword: String,
    with_order => order: i32,
    with_asks => asks: Option<Asks>,
    with_actions => actions: Vec<Action>,
});

fn source_order() -> i32 {
    100
}

impl Default for Source {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            icon: String::new(),
            keyword: String::new(),
            order: source_order(),
            asks: None,
            actions: Vec::new(),
        }
    }
}

/// When to ask a source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Asks {
    /// Only ask when at least this many characters were typed, at most 50.
    pub min_chars: u32,
    /// How long to wait for the answer, 50 to [`MAX_WAIT_MS`]; `0` is [`WAIT_MS`]. An answer that
    /// comes later is not shown.
    pub wait_ms: u32,
}

impl Asks {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Asks { with_min_chars => min_chars: u32, with_wait_ms => wait_ms: u32 });

/// Something that can be done with an item besides opening it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Action {
    /// Comes back in [`Run::action`]; not empty.
    pub id: String,
    /// What the menu says.
    pub title: String,
    /// The name of a [Lucide](https://lucide.dev/icons/) icon, or empty.
    pub icon: String,
}

impl Action {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Action { with_id => id: String, with_title => title: String, with_icon => icon: String });

/// Something that can be found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Item {
    /// Unique within the source and the same after a restart, at most 200 characters: the user
    /// can pin an item and run it months later.
    pub id: String,
    /// The first line, at most 200 characters. This is what is matched first.
    pub title: String,
    /// The second line, at most 300 characters. Not matched.
    pub subtitle: String,
    /// The name of a [Lucide](https://lucide.dev/icons/) icon, `emoji:` with an emoji, or `file:`
    /// with a file ending for the system's icon of such files: `file:pdf`. Empty for
    /// [`Source::icon`].
    pub icon: String,
    /// Other words it is found by, at most 64 characters each. They count a little less than the
    /// title.
    pub words: Vec<String>,
    /// Typing exactly this word and a space lists this item, at most 16 characters.
    pub keyword: String,
    /// Two items of any source with the same text here are the same thing, and only the better
    /// match is shown: the path of a program.
    pub same_as: String,
    /// What can be done with it besides opening it; empty for [`Source::actions`].
    pub actions: Vec<Action>,
}

fuyu_api::setters!(Item {
    with_subtitle => subtitle: String,
    with_icon => icon: String,
    with_words => words: Vec<String>,
    with_keyword => keyword: String,
    with_same_as => same_as: String,
    with_actions => actions: Vec<Action>,
});

impl Item {
    /// An item with only an id and a title.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            ..Self::default()
        }
    }
}

/// The whole list of one source. It replaces what was given before.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Items {
    /// [`Source::id`].
    pub source: String,
    /// Names this state of the list, such as a count of its changes. Kept and handed back by
    /// [`SearchSource::register`], so a source can see that nothing changed and not put the list
    /// again. May be empty.
    #[serde(default)]
    pub mark: String,
    /// At most [`MAX_ITEMS`].
    pub items: Vec<Item>,
}

impl Items {
    pub fn new(source: String, items: Vec<Item>) -> Self {
        Self { source, items, ..Self::default() }
    }
}

fuyu_api::setters!(Items { with_mark => mark: String });

/// What changed in the list of one source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Change {
    /// [`Source::id`].
    pub source: String,
    /// The [`Items::mark`] this change starts from. When something else is kept, nothing is
    /// changed and the call fails with [`STALE`].
    pub was: String,
    /// The mark afterwards.
    #[serde(default)]
    pub mark: String,
    /// New items, and items to replace by id.
    #[serde(default)]
    pub put: Vec<Item>,
    /// Ids of items to take away.
    #[serde(default)]
    pub gone: Vec<String>,
}

impl Change {
    pub fn new(source: String, was: String) -> Self {
        Self { source, was, ..Self::default() }
    }
}

fuyu_api::setters!(Change { with_mark => mark: String, with_put => put: Vec<Item>, with_gone => gone: Vec<String> });

/// What the search plugin keeps of a source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Held {
    /// The [`Items::mark`] of its list; empty when there is none.
    pub mark: String,
    /// How many items the list has.
    pub count: u32,
}

impl Held {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Held { with_mark => mark: String, with_count => count: u32 });

/// One source of the calling plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// [`Source::id`].
    pub id: String,
}

impl Id {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// An item that answers a question.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Found {
    /// The item.
    pub item: Item,
    /// How well it matches, `0.0` to `1.0`. As a measure: a title that equals the text gets `1.0`
    /// in a list, one that starts with it `0.9`, one that has it inside `0.6`.
    pub score: f32,
}

impl Found {
    /// An item and how well it matches.
    pub fn new(item: Item, score: f32) -> Self {
        Self { item, score }
    }
}

/// The answer to [`Asked::Look`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Answer {
    /// [`Look::query`].
    pub query: u64,
    /// [`Source::id`].
    pub source: String,
    /// At most [`MAX_FOUND`], the best first. Answer with none too: the user is told that the
    /// search is over only when everybody has answered.
    pub items: Vec<Found>,
    /// Why it could not be looked up.
    pub problem: Option<String>,
}

impl Answer {
    pub fn new(query: u64, source: String, items: Vec<Found>) -> Self {
        Self { query, source, items, ..Self::default() }
    }
}

fuyu_api::setters!(Answer { with_problem => problem: Option<String> });

/// A source of some plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Who {
    /// The plugin: `@fuyu/todos`.
    pub plugin: String,
    /// [`Source::id`].
    pub source: String,
}

impl Who {
    /// A source of some plugin.
    pub fn new(plugin: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            plugin: plugin.into(),
            source: source.into(),
        }
    }
}

/// Look something up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Look {
    /// Goes back in [`Answer::query`].
    pub query: u64,
    /// What the user typed, trimmed, at most [`MAX_TEXT`] characters, never empty.
    pub text: String,
    /// Who is asked. Do nothing when you are not among them.
    pub who: Vec<Who>,
}

impl Look {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Look { with_query => query: u64, with_text => text: String, with_who => who: Vec<Who> });

impl Look {
    /// Whether this source of this plugin is asked.
    pub fn is_for(&self, plugin: &str, source: &str) -> bool {
        self.who
            .iter()
            .any(|who| who.plugin == plugin && who.source == source)
    }
}

/// Nobody waits for the answer to this question any more.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Stop {
    /// [`Look::query`].
    pub query: u64,
}

impl Stop {
    pub const fn new(query: u64) -> Self {
        Self { query }
    }
}

/// Something about a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Asked {
    /// Look something up and answer with [`SearchSource::answer`].
    Look(Look),
    /// Stop looking. Sent before the next question, and when the user leaves.
    Stop(Stop),
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "read_unknown")] fuyu_api::Json),
}

fn read_unknown<'de, D: serde::Deserializer<'de>>(de: D) -> Result<fuyu_api::Json, D::Error> {
    fuyu_api::unknown_variant(de, &["look", "stop"])
}

/// The user picked an item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Run {
    /// Goes back in [`Ran::run`].
    pub run: u64,
    /// The plugin the item is from.
    pub plugin: String,
    /// The [`Source::id`] the item is from.
    pub source: String,
    /// [`Item::id`]. It can be from an answer given long ago: the user can pin an item.
    pub item: String,
    /// [`Item::title`] as it was shown.
    pub title: String,
    /// [`Action::id`]; empty to open the item, which is what Enter does.
    pub action: String,
    /// What was in the search box, without the word that picked the source.
    pub text: String,
}

impl Run {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Run {
    with_run => run: u64,
    with_plugin => plugin: String,
    with_source => source: String,
    with_item => item: String,
    with_title => title: String,
    with_action => action: String,
    with_text => text: String,
});

impl Run {
    /// Whether the item is from this source of this plugin.
    pub fn is_for(&self, plugin: &str, source: &str) -> bool {
        self.plugin == plugin && self.source == source
    }
}

/// How a [`Run`] went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ran {
    /// [`Run::run`].
    pub run: u64,
    /// Why it was not done; search stays open and shows it.
    pub problem: Option<String>,
    /// Something to tell the user, at most 120 characters; search stays open and shows it.
    #[serde(default)]
    pub message: String,
    /// Search stays open.
    #[serde(default)]
    pub keep_open: bool,
    /// A page of the calling plugin to show on the island instead of search: the `id` of an
    /// `island.page/v2` point in its manifest.
    #[serde(default)]
    pub page: String,
}

impl Ran {
    pub fn new(run: u64) -> Self {
        Self { run, ..Self::default() }
    }
}

fuyu_api::setters!(Ran {
    with_problem => problem: Option<String>,
    with_message => message: String,
    with_keep_open => keep_open: bool,
    with_page => page: String,
});

service! {
    /// Things found by search, added by plugins.
    pub trait SearchSource as SearchSourceV1 = "search.source/v1" {
        /// Add a source or replace what is known about it; its list is kept. Call it in `start`,
        /// each time.
        async fn register(Source) -> Held;
        /// Give the whole list of a source; how many items were kept.
        async fn put(Items) -> Held;
        /// Give what changed in the list of a source since the last time.
        async fn change(Change) -> Held;
        /// Take a source away with its list; whether there was one.
        async fn remove(Id) -> bool;
        /// Answer a question; whether it was still wanted.
        async fn answer(Answer) -> bool;
        /// Tell how running an item went; whether anybody waited for it.
        async fn ran(Ran) -> bool;
        /// Look something up, or stop looking.
        event asked -> Asked;
        /// The user picked an item.
        event run -> Run;
        /// The search plugin has no lists: register your sources and put their lists again.
        event wanted -> ();
    }
}
