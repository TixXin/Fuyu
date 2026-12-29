use std::{any::Any, rc::Rc};

use app_kit::form::{Form, FormEvent, Value};
use gpui::{Context, Entity};

use super::{FreshSettings, pages};

impl FreshSettings {
    pub(crate) fn shown_page(&self) -> String {
        self.at.to_string()
    }

    pub(crate) fn query(&self) -> String {
        self.panels.query.to_string()
    }

    pub(crate) fn form(&self) -> Entity<Form> {
        self.form.clone()
    }

    pub(crate) fn listed(&self) -> Vec<String> {
        let (_, changed) = pages::Index::read(&self.known, app_kit::Lang::En, &super::SettingsLayout::default(), &Default::default());
        changed.iter().flat_map(|section| section.items.iter().map(|item| item.id.to_string())).collect()
    }

    pub(crate) fn has_read(&self, plugin: &str) -> bool {
        self.known.plugins.get(plugin).is_some_and(Result::is_ok)
    }

    pub(crate) fn change(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        let key = key.to_owned().into();
        self.form.update(cx, |_, cx| cx.emit(FormEvent::Change { key, value }));
    }

    pub(crate) fn finds(&mut self, query: &str) -> Vec<(String, String, String)> {
        let found = self.panels.found(query);
        let rows = found.iter().flat_map(|section| &section.items);
        rows.map(|item| {
            let field = pages::field_of(&item.id).unwrap_or_default().to_owned();
            (pages::page_of(&item.id).to_owned(), field, item.label.to_string())
        }).collect()
    }

    pub(crate) fn rounds(&self) -> (u64, u64) {
        (self.known.stamp, self.panels.rounds())
    }

    pub(crate) fn arranged(&self) -> [Rc<dyn Any>; 2] {
        [self.shelf.listing.lines.clone(), self.market.listing.lines.clone()]
    }
}
