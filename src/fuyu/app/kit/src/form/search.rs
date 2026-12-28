use std::time::Duration;

use gpui::{Context, EventEmitter, SharedString};

use super::Form;
use crate::select::Select;

pub const SEARCH_SETTLES: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq)]
pub struct FormSearched {
    pub key: SharedString,
    pub query: SharedString,
}

impl EventEmitter<FormSearched> for Form {}

impl Form {
    pub fn suggests(&mut self, key: SharedString, cx: &mut Context<Self>) {
        if self.suggesting.insert(key) {
            cx.notify();
        }
    }

    pub fn set_matches(&mut self, key: SharedString, query: SharedString, ids: Vec<SharedString>, cx: &mut Context<Self>) {
        self.matched.insert(key, (query, ids));
        cx.notify();
    }

    pub(super) fn searching(&self, mut select: Select, key: &SharedString, cx: &Context<Self>) -> Select {
        if let Some((query, ids)) = self.matched.get(key) {
            select = select.matched(query.clone(), ids.clone());
        }
        let (this, key) = (cx.entity().downgrade(), key.clone());
        select.on_query(move |query, cx| {
            let _ = this.update(cx, |_, cx| cx.emit(FormSearched { key: key.clone(), query }));
        })
    }
}
