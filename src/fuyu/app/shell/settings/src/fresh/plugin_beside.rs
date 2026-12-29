use std::rc::Rc;

use app_kit::{
    Lang, Theme, Tone,
    form::{Control, Field, Form, FormEvent, FormSpec, Section, Value},
    switch_table::Switch, toggle::Toggle,
};
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, ScrollHandle, SharedString, Styled, Subscription, Window, div};

use super::{
    FreshSettings, pages,
    places::{rows, ways},
};
use crate::{Word, commands, island, spec::said, wings};

const PLACE: &str = "place/";
const RELOAD_BAR: &str = "reload-places-bar";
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
    fn bar_field(&self, field: &mut Field, mut switch: Switch, lang: Lang, cx: &Context<Self>) {
        let blocked = switch.is_blocked();
        self.topics.visibility.bind(&mut switch, self.known.stamp, lang);
        let this = cx.weak_entity();
        let page = self.at.clone();
        let title = field.title.clone();
        let hint = if switch.is_blocked() { switch.blocked.clone() } else { field.help.clone() };
        field.beside = true;
        field.blocked = switch.blocked.clone();
        field.control = Control::Custom(Rc::new(move |_, _| {
            let this = this.clone();
            let page = page.clone();
            let key = switch.id.clone();
            let toggle = Toggle::new("control", title.clone(), switch.on).bare().hint(hint.clone())
                .disabled(blocked).on_change(move |on, window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if this.at == page && let Some(plugin) = pages::plugin_of(&page) {
                            this.place_bar(plugin, &key, on, window, cx);
                        }
                    });
                });
            div().w_full().flex().justify_end().child(toggle).into_any_element()
        }));
    }

    fn placed_fields(&self, plugin: &str, lang: Lang, cx: &Context<Self>) -> Vec<Field> {
        let known = &self.known;
        let tray_off = if cfg!(target_os = "macos") { Word::PlacesMenuBarOff } else { Word::PlacesTrayOff };
        let hidden = [
            known.island_off.then_some(Word::PlacesIslandOff),
            known.island_off.then_some(Word::PlacesIslandOff),
            (!known.desktop.settings.on).then_some(Word::PlacesDeskOff),
            (!known.tray.visible).then_some(tray_off),
        ];
        let switches = rows::of(known, plugin, lang);
        let reload = switches[0].iter().any(|switch| switch.is_blocked());
        let mut fields = Vec::new();
        for ((way, switches), hidden) in ways(&rows::OWN, lang).into_iter().zip(switches).zip(hidden) {
            let many = switches.len() > 1;
            for switch in switches {
                let named = many || (way.id == rows::BAR && reload && !switch.title.is_empty());
                let title = if named { format!("{} · {}", way.title, switch.title).into() } else { way.title.clone() };
                let mut field = Field::new(format!("{PLACE}{}/{}", way.id, switch.id), title, Control::Toggle(switch.on))
                    .help(hidden.map(|word| word.shared(lang)).unwrap_or_default());
                if way.id == rows::BAR {
                    self.bar_field(&mut field, switch, lang, cx);
                } else {
                    field.blocked = switch.blocked;
                }
                fields.push(field);
            }
            if way.id == rows::BAR && reload {
                fields.push(Field::new(RELOAD_BAR, Word::BarItems.shared(lang), Control::Button {
                    label: Word::ReadAgain.shared(lang), tone: Tone::Plain, confirm: None,
                }));
            }
        }
        fields
    }

    fn wing_fields(&self, plugin: &str, lang: Lang) -> Vec<Field> {
        let known = &self.known;
        if !wings::is_on(&known.wings) {
            return Vec::new();
        }
        let fields = wings::PLACES.iter().flat_map(|part| part.fields(&known.island, &known.facts, lang))
            .filter(|field| field.key.strip_prefix(WING).is_some_and(|page| known.facts.owner(page) == plugin)).collect();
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
            (Word::PluginPlaces, self.placed_fields(plugin, lang, cx).into_iter().chain(self.wing_fields(plugin, lang)).collect()),
            (Word::TabShortcuts, self.key_fields(plugin, lang)),
        ].into_iter().filter(|(_, fields)| !fields.is_empty())
            .map(|(title, fields)| Section { title: title.shared(lang), fields, ..Section::default() })
            .collect();
        self.beside.is_bare = sections.is_empty();
        let name = pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout);
        self.beside.form.update(cx, |form, cx| form.respec(FormSpec { name, sections, search: false }, window, cx));
    }

    fn beside_event(&mut self, form: &Entity<Form>, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if form != &self.beside.form { return }
        if let FormEvent::Press(key) = event && key == RELOAD_BAR {
            return self.reload(cx);
        }
        let FormEvent::Change { key, value } = event else { return };
        if let Some((way, switch)) = key.strip_prefix(PLACE).and_then(|place| place.split_once('/')) {
            if way != rows::BAR && let Value::Flag(on) = value {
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
        (!self.beside.is_bare).then(|| Form::in_scroll(&self.beside.form, &self.scroll).into_any_element())
    }
}
