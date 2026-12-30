use std::{cell::OnceCell, rc::Rc};

use app_kernel::{KeyError, KeyOutcome, KeySnapshot, Status};

use app_kit::{
    Lang, Theme, Tone,
    form::{Control, Field, Form, FormEvent, FormListening, FormSpec, Section, Value},
    switch_table::Switch, toggle::Toggle,
};
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, ScrollHandle, SharedString, Styled, Subscription, Window, div};

use super::{
    FreshSettings, pages,
    places::{rows, ways},
    topics::order::BesideStep,
};
use crate::{CommandKey, Word, commands, island, spec::said, wings};

const PLACE: &str = "place/";
const RELOAD_BAR: &str = "reload-places-bar";
const WING: &str = "island/wing_page/";

pub(super) struct Beside {
    form: Entity<Form>,
    is_bare: bool,
    listening: Option<(SharedString, Option<CommandKey>)>,
    round: u64,
    _heard: [Subscription; 3],
}

impl Beside {
    pub(super) fn new(window: &Window, cx: &mut Context<FreshSettings>) -> Self {
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let heard = [
            cx.subscribe_in(&form, window, FreshSettings::beside_event),
            cx.subscribe_in(&form, window, FreshSettings::keys_listening),
            cx.subscribe_in(&form, window, FreshSettings::beside_listening),
        ];
        Self { form, is_bare: true, listening: None, round: 0, _heard: heard }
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
                } else if self.beside_writing(&field.key) {
                    field.blocked = Word::SavingSetting.shared(lang);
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
            if self.beside_writing(&field.key) {
                field.blocked = Word::SavingSetting.shared(lang);
            }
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
        for field in &mut fields {
            if self.beside_writing(&field.key) {
                field.blocked = Word::SavingSetting.shared(lang);
                field.default = None;
            } else if !self.known.keys.available() {
                field.blocked = Word::KeysUnsure.shared(lang);
                field.default = None;
            }
        }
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
        let Some(owner) = pages::plugin_of(&self.at) else { return };
        if !self.loaded || !self.plugin_edit.has_read(self.reading.get()) || self.beside_writing(key) {
            return self.show_beside(window, cx);
        }
        if let Some((way, switch)) = key.strip_prefix(PLACE).and_then(|place| place.split_once('/')) {
            if way != rows::BAR && let Value::Flag(on) = value
                && let Some(field) = self.placed_fields(owner, Theme::of(cx).lang, cx).into_iter().find(|field|
                    field.key == *key && field.blocked.is_empty() && field.control.value().as_ref() != Some(value)) {
                self.place(way, switch, *on, Some((field.key, field.title)), window, cx);
            }
        } else if let (Some(page), Value::Text(side)) = (key.strip_prefix(WING), value) {
            if let Some(field) = self.wing_fields(owner, Theme::of(cx).lang).into_iter().find(|field|
                field.key == *key && field.blocked.is_empty() && field.control.value().as_ref() != Some(value)) {
                self.seat(page, side, (field.key, field.title), window, cx);
            }
        } else if let (Some((plugin, _)), Value::Text(keys)) = (commands::parts(key), value) && plugin == owner {
            self.change_command(key, keys, window, cx);
        }
        self.show_beside(window, cx);
    }

    pub(super) fn plugin_beside(&self) -> Option<AnyElement> {
        (!self.beside.is_bare).then(|| Form::in_scroll(&self.beside.form, &self.scroll).into_any_element())
    }

    pub(super) fn beside_control(&self, key: &SharedString, cx: &Context<Self>) -> bool {
        let Some(plugin) = pages::plugin_of(&self.at) else { return false };
        let Some(value) = self.beside.form.read(cx).value(key) else { return false };
        let lang = Theme::of(cx).lang;
        let fields = if key.starts_with(PLACE) {
            self.placed_fields(plugin, lang, cx)
        } else if key.starts_with(WING) {
            self.wing_fields(plugin, lang)
        } else {
            self.key_fields(plugin, lang)
        };
        let mut fields = fields.iter().filter(|field| field.key == *key);
        fields.next().is_some_and(|field| field.blocked.is_empty() && field.control.value().as_ref() == Some(&value))
            && fields.next().is_none()
    }
}

pub(super) struct CommandStep {
    original: CommandKey,
    saved: Rc<OnceCell<KeySnapshot>>,
}

impl CommandStep {
    pub(super) fn confirmed(&self) -> bool {
        self.saved.get().is_some()
    }

    pub(super) fn current(&self, view: &FreshSettings, plugin: &str, key: &str) -> bool {
        let row = self.original.row();
        row.plugin == plugin && commands::parts(key) == Some((plugin, row.id.as_str()))
            && view.known.facts.commands.iter().filter(|one| one.plugin == plugin && one.id == row.id).count() == 1
            && self.saved.get().is_some_and(|saved| view.known.keys.current_for(&self.original).and_then(CommandKey::snapshot) == Ok(saved))
    }
}

impl FreshSettings {
    fn original_command(&self, key: &str) -> Option<CommandKey> {
        let (plugin, id) = commands::parts(key)?;
        if pages::plugin_of(&self.at) != Some(plugin) || !self.known.keys.available() { return None; }
        let mut rows = self.known.keys.rows().iter().filter(|item| item.row().plugin == plugin && item.row().id == id);
        let original = rows.next()?;
        (rows.next().is_none() && original.snapshot().is_ok()).then(|| original.clone())
    }

    fn beside_listening(&mut self, _: &Entity<Form>, event: &FormListening, window: &mut Window, cx: &mut Context<Self>) {
        self.beside.round += 1;
        if event.on {
            self.beside.listening = Some((event.key.clone(), self.original_command(&event.key)));
        } else {
            let round = self.beside.round;
            cx.defer_in(window, move |this, _, _| {
                if this.beside.round == round {
                    this.beside.listening = None;
                }
            });
        }
    }

    fn change_command(&mut self, key: &SharedString, keys: &str, window: &mut Window, cx: &mut Context<Self>) {
        let original = match self.beside.listening.take() {
            Some((heard, original)) if heard == *key => original,
            Some(_) => return,
            None => self.original_command(key),
        };
        let Some(original) = original else { return };
        let row = original.row();
        let title = said(&row.title, Theme::of(cx).lang);
        if self.known.keys.current_for(&original) != Ok(&original) {
            self.say_problem_of(&title, Word::NotSaved, Word::KeysMoved.text(Theme::of(cx).lang), cx);
            return;
        }
        let kept = (keys != row.usual).then(|| keys.to_owned());
        if original.snapshot().is_ok_and(|before| before.override_key() == kept.as_deref()) { return; }
        let step = CommandStep { original: original.clone(), saved: Rc::default() };
        let saved = step.saved.clone();
        self.begin_beside(key.clone(), title.clone(), BesideStep::Command(step), cx);
        self.write_command(original, kept, title, Some(saved), window, cx);
    }

    pub(super) fn undo_command(&mut self, step: &CommandStep, title: SharedString, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (Ok(before), Some(saved)) = (step.original.snapshot(), step.saved.get()) else { return false };
        let Ok(current) = self.known.keys.current_for(&step.original) else { return false };
        if current.snapshot() != Ok(saved) { return false; }
        self.changes += 1;
        self.write_command(current.clone(), before.override_key().map(str::to_owned), title, None, window, cx);
        true
    }

    fn write_command(
        &mut self, original: CommandKey, kept: Option<String>, title: SharedString,
        saved: Option<Rc<OnceCell<KeySnapshot>>>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let serial = self.changes;
        let reverting = saved.is_none();
        self.save(move |source| {
            if let Some(desk) = source.review_desk() {
                let kernel = desk.plugin_kernel().ok_or(KeyError::Unavailable)?;
                kernel.set_key_if_with_receipt(original.snapshot()?, kept.as_deref())
            } else {
                source.set_command_key(&original, kept.as_deref()).map(|result| (result, None))
            }
        }, move |this, result, _, cx| {
            if this.pending_detail(serial) {
                if let (Some(saved), Ok((KeyOutcome::Saved, Some(receipt)))) = (saved, &result) {
                    let _ = saved.set(receipt.clone());
                }
                this.detail_answer(serial, matches!(result, Ok((KeyOutcome::Saved, _))), reverting, cx);
                if let Err(why) = result {
                    let lang = Theme::of(cx).lang;
                    let plugin = pages::plugin_of(&this.at).unwrap_or_default();
                    let why = match why {
                        KeyError::Busy => Word::KeysBusy.shared(lang),
                        KeyError::Conflict => Word::KeysMoved.shared(lang),
                        KeyError::Invalid => Word::KeysInvalid.shared(lang),
                        KeyError::Occupied { plugin, command } => this.known.facts.commands.iter()
                            .find(|one| one.plugin.as_str() == plugin.as_ref() && one.id == command)
                            .map_or_else(|| Word::KeysHeld.shared(lang), |one| format!("{}{}", Word::HeldBy.text(lang), said(&one.title, lang)).into()),
                        KeyError::SaveFailed => Word::KeysUnwritten.shared(lang),
                        KeyError::Unavailable if matches!(this.known.facts.card(plugin).map(|c| &c.status), Some(Status::Off { .. })) => Word::KeysPluginOff.shared(lang),
                        KeyError::Unavailable => Word::KeysUnsure.shared(lang),
                    };
                    let what = if reverting { Word::UndoFailed } else { Word::NotSaved };
                    this.say_problem_of(&title, what, &why, cx);
                }
            }
            this.panels.look_again(cx);
            this.reload(cx);
        }, window, cx);
    }
}
