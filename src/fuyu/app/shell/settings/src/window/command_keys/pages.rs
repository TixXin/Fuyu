use std::ops::Deref;

use app_kit::form::Section;

use super::{State, commands};
use crate::pages::Now;
pub(in crate::window) use crate::pages::{CHANGED, GROUPS, PLUGINS, SHORTCUTS, find};
#[cfg(test)]
pub(in crate::window) use crate::pages::OVERVIEW;

pub(in crate::window) struct Displayed<'a> {
    now: Now<'a>,
    keys: &'a State,
}

impl<'a> Deref for Displayed<'a> {
    type Target = Now<'a>;

    fn deref(&self) -> &Self::Target {
        &self.now
    }
}

impl State {
    pub(in crate::window) fn displayed<'a>(&'a self, now: Now<'a>) -> Displayed<'a> {
        Displayed { now, keys: self }
    }
}

fn owner(section: &Section) -> Option<&str> {
    commands::parts(&section.fields.first()?.key).map(|(id, _)| id)
}

pub(in crate::window) fn changed(now: &Displayed<'_>, plugins: Vec<Section>) -> Vec<Section> {
    let mut sections = crate::pages::changed(now, plugins);
    let explicit: Vec<_> = now.facts.commands.iter().filter(|row| {
        row.key == row.usual && now.keys.rows.get(&commands::key(&row.plugin, &row.id))
            .and_then(|original| original.snapshot().ok()).is_some_and(|s| s.override_key().is_some())
    }).cloned().collect();
    if explicit.is_empty() { return sections; }
    let title = find(SHORTCUTS).expect("shortcuts page").title(now.lang);
    for mut extra in commands::sections(&explicit, now.lang) {
        let plugin = owner(&extra);
        if let Some(section) = sections.iter_mut().find(|section| owner(section) == plugin) {
            section.fields.append(&mut extra.fields);
        } else {
            extra.title = format!("{title} · {}", extra.title).into();
            sections.push(extra);
        }
    }
    sections
}
