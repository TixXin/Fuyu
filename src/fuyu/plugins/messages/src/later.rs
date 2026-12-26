use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{After, Due};

use crate::uses::TimerCalls;
use crate::book::Item;
use crate::{Act, MessagesPlugin, NEW};

pub const LATER_MS: u64 = 5 * 60_000;

const LATER: &str = "later";

pub struct Put {
    due_ms: u64,
    source: String,
    id: String,
}

impl MessagesPlugin {
    pub(crate) fn put_off(&mut self, source: String, id: String, cx: &mut Cx<Act>) {
        if self.up.take_if(|up| up.source == source && up.id == id).is_some() {
            cx.hide_banner(NEW);
        }
        self.later.retain(|put| put.source != source || put.id != id);
        self.later.push(Put { due_ms: cx.now_ms() + LATER_MS, source, id });
        self.wake_for_later(cx);
    }

    fn wake_for_later(&self, cx: &mut Cx<Act>) {
        let Some(first) = self.later.iter().map(|put| put.due_ms).min() else { return };
        let after = After { id: LATER.to_owned(), millis: first.saturating_sub(cx.now_ms()).max(1), notice: None };
        let timer = cx.service::<TimerCalls>();
        cx.send(async move { timer.after(Caller::default(), after).await });
    }

    pub(crate) fn bring_back(&mut self, due: &Due, cx: &mut Cx<Act>) {
        if due.id != LATER {
            return;
        }
        let now = cx.now_ms();
        let (ready, waiting) = std::mem::take(&mut self.later).into_iter().partition(|put| put.due_ms <= now);
        self.later = waiting;
        let ready: Vec<Put> = ready;
        let found = ready.iter().filter_map(|put| self.book.find(&put.source, &put.id));
        let mut items: Vec<Item> = found.filter(|item| !item.seen).cloned().collect();
        items.sort_by_key(|item| item.at_ms);
        self.raise(&items, cx);
        self.wake_for_later(cx);
    }
}
