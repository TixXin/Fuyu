use app_kit::{
    Lang, Theme,
    form::{Control, Field, Form, FormEvent, FormSpec, Section, Value},
};
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, ScrollHandle, SharedString, Subscription, Window};

use super::{
    FreshSettings, pages,
    places::{rows, ways},
};
use crate::{Word, commands, island, spec::said, wings};

const PLACE: &str = "place/";
const WING: &str = "island/wing_page/";

pub(super) struct Beside {
    form: Entity<Form>,
    is_bare: bool,
    _heard: [Subscription; 2],
}

impl Beside {
    pub(super) fn new(window: &Window, cx: &mut Context<FreshSettings>) -> Self {
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let heard = [cx.subscribe_in(&form, window, FreshSettings::beside_event), cx.subscribe_in(&form, window, FreshSettings::keys_listening)];
        Self { form, is_bare: true, _heard: heard }
    }

    pub(super) const fn is_bare(&self) -> bool {
        self.is_bare
    }

    pub(super) fn point(&self, key: SharedString, scroll: ScrollHandle, cx: &mut App) {
        self.form.update(cx, |form, cx| form.point(key, Some(scroll), cx));
    }
}

impl FreshSettings {
    fn placed_fields(&self, plugin: &str, lang: Lang) -> Vec<Field> {
        let known = &self.known;
        let tray_off = if cfg!(target_os = "macos") { Word::PlacesMenuBarOff } else { Word::PlacesTrayOff };
        let hidden = [
            known.island_off.then_some(Word::PlacesIslandOff),
            known.island_off.then_some(Word::PlacesIslandOff),
            (!known.desktop.settings.on).then_some(Word::PlacesDeskOff),
            (!known.tray.visible).then_some(tray_off),
        ];
        ways(&rows::OWN, lang).into_iter().zip(rows::of(known, plugin, lang)).zip(hidden).flat_map(|((way, switches), hidden)| {
            let many = switches.len() > 1;
            switches.into_iter().map(move |switch| {
                let title = if many { format!("{} · {}", way.title, switch.title).into() } else { way.title.clone() };
                Field::new(format!("{PLACE}{}/{}", way.id, switch.id), title, Control::Toggle(switch.on))
                    .help(hidden.map(|word| word.shared(lang)).unwrap_or_default())
                    .blocked(switch.blocked)
            })
        }).collect()
    }

    fn wing_fields(&self, plugin: &str, lang: Lang) -> Vec<Field> {
        let known = &self.known;
        if !wings::is_on(&known.wings) {
            return Vec::new();
        }
        let fields = wings::PLACES.iter().flat_map(|part| part.fields(&known.island, &known.facts, lang))
            .filter(|field| field.key.strip_prefix(WING).is_some_and(|page| rows::owner(page, &known.facts.cards) == plugin)).collect();
        let mut section = wings::offered(Section { fields, ..Section::default() }, &known.wings);
        let is_alone = section.fields.len() == 1;
        for field in &mut section.fields {
            if let (Some(page), Control::Choice { value, .. }) = (field.key.strip_prefix(WING), &mut field.control)
                && !island::is_page_on(&known.island, page)
            {
                *value = wings::TOP.into();
            }
            let word = Word::TabWings.text(lang);
            field.title = if is_alone { word.into() } else { format!("{word} · {}", field.title).into() };
        }
        section.fields
    }

    fn key_fields(&self, plugin: &str, lang: Lang) -> Vec<Field> {
        let own: Vec<_> = self.known.facts.commands.iter().filter(|command| command.plugin == plugin).cloned().collect();
        let mut fields: Vec<_> = commands::sections(&own, lang).into_iter().flat_map(|section| section.fields).collect();
        self.known.lock_keys(fields.iter_mut(), lang);
        fields
    }

    pub(super) fn show_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plugin) = pages::plugin_of(&self.at) else {
            if !std::mem::replace(&mut self.beside.is_bare, true) {
                self.beside.form.update(cx, |form, cx| form.respec(FormSpec::default(), window, cx));
            }
            return;
        };
        let lang = Theme::of(cx).lang;
        let sections: Vec<_> = [
            (Word::PluginPlaces, self.placed_fields(plugin, lang).into_iter().chain(self.wing_fields(plugin, lang)).collect()),
            (Word::TabShortcuts, self.key_fields(plugin, lang)),
        ].into_iter().filter(|(_, fields)| !fields.is_empty())
            .map(|(title, fields)| Section { title: title.shared(lang), fields, ..Section::default() })
            .collect();
        self.beside.is_bare = sections.is_empty();
        let name = pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout);
        self.beside.form.update(cx, |form, cx| form.respec(FormSpec { name, sections, search: false }, window, cx));
    }

    fn beside_event(&mut self, _: &Entity<Form>, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        let FormEvent::Change { key, value } = event else { return };
        if let Some((way, switch)) = key.strip_prefix(PLACE).and_then(|place| place.split_once('/')) {
            if let Value::Flag(on) = value {
                self.place(way, switch, *on, window, cx);
            }
        } else if let (Some(page), Value::Text(side)) = (key.strip_prefix(WING), value) {
            self.seat(page, side, window, cx);
        } else if let Some((plugin, id)) = commands::parts(key)
            && let Some(command) = self.known.facts.commands.iter().find(|command| command.plugin == plugin && command.id == id)
        {
            let title = said(&command.title, Theme::of(cx).lang);
            let before = self.before(key, Some(Value::Text(SharedString::from(command.key.clone()))));
            if self.topic_change(key, value, window, cx) {
                self.remember(key.clone(), title, before, cx);
            }
        }
        self.show_beside(window, cx);
    }

    pub(super) fn plugin_beside(&self) -> Option<AnyElement> {
        (!self.beside.is_bare).then(|| self.beside.form.clone().into_any_element())
    }
}
