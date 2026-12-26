use std::{path::Path, sync::{Arc, Weak}};

use app_kernel::Kernel;
use app_market::node::State;
use app_shell_core::arbiter::limits::{BODY_MAX, TITLE_MAX, cut};
use fuyu_api::PluginRuntime;

use super::{Lang, Offer, Unfit, Word, read};
use crate::engine::Engine;

const FILE_MIN: usize = 12;
const FILE_MAX: usize = 32;

struct Previous {
    version: String,
    runtime: PluginRuntime,
    kernel: Weak<Kernel>,
}

#[derive(Default)]
pub(super) struct Preview {
    previous: Option<Previous>,
    note: Option<Word>,
}

pub(super) fn inspect(file: &Path, lang: Lang, engine: Option<&Engine>) -> Result<Offer, Unfit> {
    let engine = engine.ok_or_else(|| Unfit {
        word: Word::InstallUnavailable,
        detail: "plugin engine is not ready".into(),
    })?;
    let safe = engine.in_safe_mode();
    let mut offer = read(file, engine.trusted(), lang).map_err(|mut why| {
        if why.word == Word::OfficialName && engine.stall().is_none() {
            why.word = if safe { Word::OfficialSafe } else { Word::OfficialNoMarket };
        }
        why
    })?;
    engine.fits(&offer)?;
    let node = if offer.runtime == PluginRuntime::Node && !safe {
        engine.stall().map(|stall| stall.market.node_status())
    } else {
        None
    };
    offer.preview = Preview::new(&engine.kernel(), &offer, safe, node);
    Ok(offer)
}

impl Previous {
    fn current(&self, id: &str, now: &str) -> Option<PluginRuntime> {
        if self.version != now {
            return None;
        }
        let kernel = self.kernel.upgrade()?;
        let same = kernel.plugins().iter().any(|plugin| {
            &*plugin.id == id && plugin.version == now && plugin.runtime == self.runtime
        });
        same.then_some(self.runtime)
    }
}

impl Preview {
    pub(super) fn new(kernel: &Arc<Kernel>, offer: &Offer, safe: bool, node: Option<State>) -> Self {
        let previous = kernel.plugins().into_iter().find(|plugin| plugin.id == offer.id).map(|plugin| Previous {
            version: plugin.version,
            runtime: plugin.runtime,
            kernel: Arc::downgrade(kernel),
        });
        let note = match (offer.runtime, safe, node) {
            (PluginRuntime::Rust, false, _) => None,
            (PluginRuntime::Rust, true, _) => Some(Word::InstallSafe),
            (PluginRuntime::Node, true, _) => Some(Word::NodeSafe),
            (PluginRuntime::Node, false, None) => Some(Word::NodeNoMarket),
            (PluginRuntime::Node, false, Some(State::Ready(_))) => Some(Word::NodeReady),
            (PluginRuntime::Node, false, Some(State::Downloading(_))) => Some(Word::NodePreparing),
            (PluginRuntime::Node, false, Some(State::Missing)) => Some(Word::NodeMissing),
            (PluginRuntime::Node, false, Some(State::Broken(_))) => Some(Word::NodeUnknown),
        };
        Self { previous, note }
    }
}

impl Offer {
    fn versions(&self, now: Option<&str>, lang: Lang, room: usize) -> String {
        let label = |runtime| match runtime {
            PluginRuntime::Rust => Word::RustPlugin.text(lang),
            PluginRuntime::Node => Word::NodePlugin.text(lang),
        };
        let kind = label(self.runtime);
        let old = now.and_then(|version| self.preview.previous.as_ref()?.current(&self.id, version));
        let changes_type = old.is_some_and(|runtime| runtime != self.runtime);
        let Some(now) = now.filter(|version| changes_type || *version != self.version) else {
            let version = shortened(&self.version, room.saturating_sub(kind.chars().count() + 1));
            return format!("{kind} {version}");
        };
        let (before, after) = match old {
            Some(runtime) if changes_type => (format!("{} ", label(runtime)), format!("{kind} ")),
            Some(_) => (format!("{kind} "), String::new()),
            None => (String::new(), format!("{kind} ")),
        };
        let available = room.saturating_sub(before.chars().count() + after.chars().count() + 3);
        let left = now.len().min((available / 2).max(available.saturating_sub(self.version.len())));
        format!("{before}{} → {after}{}", shortened(now, left), shortened(&self.version, available - left))
    }

    pub(super) fn question(&self, now: Option<&str>, lang: Lang) -> (String, String) {
        let question = if now.is_some() { Word::Replace } else { Word::Install };
        let title = question.text(lang).replace("{}", &cut(&self.title, 24));
        let id = shortened(&self.id, TITLE_MAX.saturating_sub(title.chars().count() + 3));
        let source = if self.official { Word::Checked } else { Word::Unchecked };
        let note = self.preview.note.map(|word| format!("{} · ", word.text(lang))).unwrap_or_default();
        let details = format!(" · {note}{} · ", source.text(lang));
        let room = BODY_MAX.saturating_sub(details.chars().count());
        let versions = self.versions(now, lang, room.saturating_sub(self.file.chars().count().min(FILE_MIN)));
        let file = shortened(&self.file, room.saturating_sub(versions.chars().count()).min(FILE_MAX));
        (format!("{title} · {id}"), format!("{versions}{details}{file}"))
    }
}

fn shortened(text: &str, limit: usize) -> String {
    let length = text.chars().count();
    if length <= limit {
        return text.to_owned();
    }
    if limit < 3 {
        return cut(text, limit);
    }
    let head = (limit - 1) / 2;
    let tail = limit - head - 1;
    let first: String = text.chars().take(head).collect();
    let last: String = text.chars().skip(length - tail).collect();
    format!("{first}…{last}")
}
