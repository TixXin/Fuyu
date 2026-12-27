use app_kit::{
    Lang, Size, Theme,
    form::{Control, Field, Form, FormEvent, FormSpec, Section, Value},
};
use gpui::{AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Subscription, Window, div};

use super::{
    FreshSettings, pages,
    places::{rows, ways},
};
use crate::{Word, commands, spec::said};

const PLACE: &str = "place/";

pub(super) struct Beside {
    form: Entity<Form>,
    is_bare: bool,
    _heard: Subscription,
}

impl Beside {
    pub(super) fn new(window: &Window, cx: &mut Context<FreshSettings>) -> Self {
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let heard = cx.subscribe_in(&form, window, FreshSettings::beside_event);
        Self { form, is_bare: true, _heard: heard }
    }

    pub(super) const fn is_bare(&self) -> bool {
        self.is_bare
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
        ways(lang).into_iter().zip(rows::of(known, plugin, lang)).zip(hidden).flat_map(|((way, switches), hidden)| {
            let many = switches.len() > 1;
            switches.into_iter().map(move |switch| {
                let title = if many { format!("{} · {}", way.title, switch.title).into() } else { way.title.clone() };
                Field::new(format!("{PLACE}{}/{}", way.id, switch.id), title, Control::Toggle(switch.on))
                    .help(hidden.map(|word| word.shared(lang)).unwrap_or_default())
                    .blocked(switch.blocked)
            })
        }).collect()
    }

    fn key_fields(&self, plugin: &str, lang: Lang) -> Vec<Field> {
        let own: Vec<_> = self.known.facts.commands.iter().filter(|command| command.plugin == plugin).cloned().collect();
        commands::sections(&own, lang).into_iter().flat_map(|section| section.fields).collect()
    }

    pub(super) fn show_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plugin) = pages::plugin_of(&self.at) else { return };
        let lang = Theme::of(cx).lang;
        let sections: Vec<_> = [
            (Word::PluginPlaces, self.placed_fields(plugin, lang)),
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
                self.place(way, switch, *on, cx);
            }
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

    pub(super) fn plugin_beside(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let feedback = self.topic_feedback(theme, cx);
        (!self.beside.is_bare || feedback.is_some()).then(|| {
            div().w_full().flex().flex_col().gap(theme.space(Size::M))
                .children((!self.beside.is_bare).then(|| self.beside.form.clone()))
                .children(feedback)
                .into_any_element()
        })
    }
}
