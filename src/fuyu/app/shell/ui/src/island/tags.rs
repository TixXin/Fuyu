use std::{collections::BTreeSet, rc::Rc};

use app_kit::{Size, Theme, Tip, Tone, icon::Icon, icon::IconSource, lively, unit};
use app_shell_core::arbiter::{
    banner::Banner,
    form::{DROP_MS, TAGS_MOST},
    notices::Mode,
};
use app_shell_native::Outline;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseUpEvent, ParentElement, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{Face, Island, now};
use crate::{host::{Deed, HoverEntry}, letters::lettered, words::{Word, named}};

const KEY: &str = "fuyu#tag/";
const WIDE: [f32; TAGS_MOST] = [220.0, 190.0, 160.0, 140.0];
const TALL: f32 = 28.0;
const STRING: f32 = 6.0;
const GAP: f32 = 6.0;
const EDGE: f32 = 8.0;
const PULL: f32 = 12.0;
const LEAST_STAY_MS: f64 = 800.0;

pub(super) type Key = (String, String);

#[derive(Default)]
pub(super) struct Tags {
    pulled: Option<Key>,
    later: BTreeSet<Key>,
    fold_at: Option<f64>,
    pressed: Option<(Key, f32)>,
    known: Vec<Key>,
    read: Option<Key>,
    as_card: BTreeSet<Key>,
}

struct Row {
    area: Outline,
    tags: Vec<Key>,
    above: bool,
}

pub(super) fn key_of(banner: &Banner) -> Key {
    (banner.plugin.clone(), banner.id.clone())
}

pub(super) fn is_tag(key: &str) -> bool {
    key.starts_with(KEY)
}

impl Tags {
    pub(super) fn due_at(&self) -> Option<f64> {
        self.fold_at
    }

    fn is_pulled(&self, banner: &Banner) -> bool {
        self.pulled.as_ref().is_some_and(|(plugin, id)| banner.is(plugin, id))
    }

    pub(super) fn hover(&mut self, inside: bool, delay: f64, at: f64) {
        self.fold_at = (!inside && self.pulled.is_some()).then(|| at + delay.max(LEAST_STAY_MS));
    }
}

impl Island {
    pub(super) fn settle_tags(&mut self, cx: &mut Context<Self>) {
        self.finish_reading(cx);
        let queue = self.desk.banners();
        let gone = |(plugin, id): &Key| queue.banner(plugin, id).is_none();
        self.tags.later.retain(|key| !gone(key));
        self.tags.as_card.retain(|key| !gone(key));
        self.tags.pulled.take_if(|key| gone(key));
        if self.tags.pulled.is_none() {
            self.tags.fold_at = None;
        }
        if self.is_open() || self.is_hidden() || self.desk.is_quiet() || self.picture.is_some() || self.said.is_some() {
            return;
        }
        if self.is_tucked() {
            let drops = self.notices.iter().filter(|notice| self.mode_of(&notice.banner) == Mode::Drop);
            let as_card: Vec<Key> = drops.map(|notice| key_of(&notice.banner)).collect();
            self.tags.as_card.extend(as_card);
        }
        let queue = self.desk.banners();
        let parked: Vec<Key> = queue.parked().map(key_of).collect();
        let wanted: Vec<Banner> = self.notices.iter()
            .filter_map(|notice| queue.banner(&notice.banner.plugin, &notice.banner.id))
            .filter(|banner| !self.tags.is_pulled(banner) && self.hangs(banner))
            .filter(|banner| !parked.contains(&key_of(banner)))
            .cloned().collect();
        let misplaced: Vec<Key> = queue.parked()
            .filter(|banner| !self.hangs(banner))
            .map(key_of).collect();
        let at = now(cx);
        for banner in wanted {
            let shown = self.desk.banners().shown().is_some_and(|shown| shown.is(&banner.plugin, &banner.id));
            if self.reminders.first_seen(&banner) {
                if !shown {
                    self.tell(Deed::BannerShown { plugin: banner.plugin.clone(), id: banner.id.clone() }, cx);
                }
                self.start_lights(&banner, at, cx);
            }
            let told = self.desk.park(&banner.plugin, &banner.id, Some(at + DROP_MS), at);
            self.hear(told, cx);
        }
        self.fold_what_has_no_room(cx);
        for (plugin, id) in misplaced {
            let told = self.desk.asked_for(&plugin, &id, at);
            self.hear(told, cx);
        }
        let known: Vec<Key> = self.desk.banners().parked().map(key_of).collect();
        if known != self.tags.known {
            self.tags.known = known;
            self.sync_hover_entries(cx);
        }
    }

    fn hangs(&self, banner: &Banner) -> bool {
        match self.mode_of(banner) {
            Mode::Tag | Mode::Window => true,
            Mode::Drop => !self.tags.as_card.contains(&key_of(banner)),
            _ => false,
        }
    }

    fn finish_reading(&mut self, cx: &mut Context<Self>) {
        let Some((plugin, id)) = self.tags.read.take() else { return };
        let ordinary = self.desk.banners().banner(&plugin, &id).is_some_and(|banner| !banner.stays());
        if ordinary && self.desk.banners().shown().is_some_and(|banner| banner.is(&plugin, &id)) {
            self.closed.touched = true;
            let told = self.desk.looked_away(now(cx));
            self.hear(told, cx);
        }
    }

    fn fold_what_has_no_room(&mut self, cx: &mut Context<Self>) {
        let hanging = self.hanging();
        let extra: Vec<Key> = self.desk.banners().parked()
            .filter(|banner| !banner.stays()).map(key_of)
            .filter(|key| !hanging.contains(key)).collect();
        for (plugin, id) in extra {
            let told = self.desk.fold_in(&plugin, &id, now(cx));
            self.hear(told, cx);
        }
    }

    fn hanging(&self) -> Vec<Key> {
        self.desk.banners().parked().map(key_of)
            .filter(|key| !self.tags.later.contains(key) && !self.stuck.holds(key))
            .take(TAGS_MOST).collect()
    }

    fn hanging_as(&self, drops: bool) -> Vec<Key> {
        let is_drop = |key: &Key| {
            self.desk.banners().banner(&key.0, &key.1).is_some_and(|banner| self.mode_of(banner) == Mode::Drop)
        };
        self.hanging().into_iter().filter(|key| is_drop(key) == drops).collect()
    }

    pub(super) fn dripping(&self) -> Vec<Key> {
        self.hanging_as(true)
    }

    pub(super) fn put_off(&self, key: &Key) -> bool {
        self.tags.later.contains(key)
    }

    pub(super) fn is_read(&self, banner: &Banner) -> bool {
        self.tags.is_pulled(banner)
    }

    pub(super) fn hangs_things(&self) -> bool {
        let rests = matches!(self.face, Face::Bar | Face::Strip) && self.wanted_face() == self.face;
        rests && self.picture.is_none() && !self.is_hidden() && !self.lets_through() && !self.flashing() && !self.shows_column()
    }

    pub(super) fn has_put_off(&self) -> bool {
        self.desk.banners().parked().count() > self.hanging().len()
    }

    pub(super) fn tag_cards(&self) -> Vec<HoverEntry> {
        self.desk.banners().parked().map(|banner| {
            let notice = self.notices.iter().find(|one| one.banner.is(&banner.plugin, &banner.id));
            let key: SharedString = format!("{KEY}{}#{}", banner.plugin, banner.id).into();
            HoverEntry {
                key: key.clone(),
                plugin: key,
                title: banner.title.clone().into(),
                body: banner.body.clone().into(),
                icon: notice.and_then(|one| one.icon.clone()).or_else(|| Some(IconSource::Name("message-circle-question-mark".into()))),
                tone: if banner.stays() { Tone::Warn } else { notice.map(|one| one.tone).unwrap_or_default() },
                lane: banner.lane,
                ..HoverEntry::default()
            }
        }).collect()
    }

    pub(super) fn open_tag(&mut self, entry: &str, window: &mut Window, cx: &mut Context<Self>) {
        let found = self.desk.banners().parked().map(key_of)
            .find(|(plugin, id)| entry.strip_prefix(KEY) == Some(format!("{plugin}#{id}").as_str()));
        if let Some(key) = found {
            self.pull_tag(key, window, cx);
        }
    }

    pub(crate) fn accessible_pull_tag(
        island: gpui::WeakEntity<Self>,
        key: Key,
    ) -> impl Fn(Option<&gpui::accesskit::ActionData>, &mut Window, &mut gpui::App) {
        move |_, window, cx| {
            drop(island.update(cx, |island, cx| {
                island.pull_tag_from_reader(key.clone(), window, cx);
            }));
        }
    }

    pub(crate) fn pull_tag_from_reader(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        if self.hangs_things() && !self.popups.is_open() && !self.resize.menu {
            self.pull_tag(key, window, cx);
        }
    }

    pub(super) fn pull_tag(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_hidden() || !self.desk.banners().parked().any(|banner| banner.is(&key.0, &key.1)) {
            return;
        }
        self.tags.later.remove(&key);
        self.tags.fold_at = None;
        self.tags.pulled = Some(key.clone());
        self.bring_up(&key.0, &key.1, window, cx);
    }

    pub(super) fn put_off_tag(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        if self.tags.later.insert(key) {
            self.sync_hover_entries(cx);
            self.changed(window, cx);
        }
    }

    pub(super) fn has_pulled_tag(&self) -> bool {
        self.tags.pulled.is_some() && self.desk.banners().shown().is_some_and(|banner| self.tags.is_pulled(banner))
    }

    pub(super) fn fold_tag(&mut self) {
        let sent = self.desk.banners().shown().is_some_and(|banner| self.sent.queued(banner));
        if !sent {
            self.tags.read = self.tags.pulled.take();
            self.tags.fold_at = None;
        }
    }

    pub(super) fn fold_tag_in_time(&mut self, at: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.hold_drop(at);
        if self.tags.fold_at.is_none_or(|due| at < due) {
            return;
        }
        let writes = matches!(
            app_kit::input::editor_focus(window, cx),
            app_kit::input::EditorFocus::Filled | app_kit::input::EditorFocus::Composing
        );
        if !writes && self.shown.asking.is_none() {
            self.fold_tag();
        }
        if self.tags.pulled.is_some() {
            self.tags.fold_at = Some(at + LEAST_STAY_MS);
        }
    }

    fn tag_row(&self, shape: Outline) -> Option<Row> {
        if !self.hangs_things() {
            return None;
        }
        let tags = self.hanging_as(false);
        if tags.is_empty() {
            return None;
        }
        let count = tags.len() as f32;
        let stage = self.room.width as f32;
        let width = (count * WIDE[tags.len() - 1] + (count - 1.0) * GAP).min(stage - 2.0 * EDGE);
        let middle = shape.left + shape.width / 2.0;
        let left = (middle - width / 2.0).clamp(EDGE, (stage - width - EDGE).max(EDGE));
        let above = self.put.stage().is_anchored_below();
        let height = STRING + TALL;
        let top = if above { shape.top - height } else { shape.top + shape.height };
        let radius = TALL / 2.0;
        Some(Row {
            area: Outline { left, top, width, height, radii: [radius; 4], ..Outline::default() },
            tags,
            above,
        })
    }

    pub(super) fn tags_area(&self, shape: Outline) -> Option<Outline> {
        self.tag_row(shape).map(|row| row.area)
    }

    pub(super) fn draw_tags(&self, theme: &Rc<Theme>, shape: Outline, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = self.tag_row(shape)?;
        let count = row.tags.len() as f32;
        let wide = (row.area.width - (count - 1.0) * GAP) / count;
        let fade = Animation::new(theme.motion.base).with_easing(gpui::ease_out_quint());
        let tags = row.tags.into_iter().filter_map(|key| {
            let tag = self.draw_tag(&key, wide, row.above, theme, cx)?;
            let id = SharedString::from(format!("tag-in {}#{}", key.0, key.1));
            Some(tag.with_animation(id, fade.clone(), |tag, share| tag.opacity(share)))
        });
        let area = row.area;
        Some(lettered(theme)
            .id("tags")
            .role(Role::Group)
            .aria_label(Word::Tags.shared(theme.lang))
            .absolute()
            .left(px(area.left)).top(px(area.top)).w(px(area.width)).h(px(area.height))
            .flex().gap(px(GAP))
            .children(tags)
            .into_any_element())
    }

    fn draw_tag(&self, key: &Key, wide: f32, above: bool, theme: &Rc<Theme>, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let banner = self.desk.banners().banner(&key.0, &key.1)?;
        let notice = self.notices.iter().find(|one| one.banner.is(&key.0, &key.1));
        let icon = notice.and_then(|one| one.icon.clone()).unwrap_or_else(|| IconSource::Name("message-circle-question-mark".into()));
        let title: SharedString = if banner.title.is_empty() { banner.body.clone().into() } else { banner.title.clone().into() };
        let label = named(&title, &banner.body, theme.lang);
        let colors = &theme.colors;
        let (focus, over) = (colors.focus, colors.edge_over);
        let string = div().flex_none().w(px(2.0)).h(px(STRING)).bg(theme.tone(Tone::Warn));
        let (press, let_go, clicked, typed) = (key.clone(), key.clone(), key.clone(), key.clone());
        let accessible = Self::accessible_pull_tag(cx.weak_entity(), key.clone());
        let body = div()
            .id(SharedString::from(format!("tag {}#{}", key.0, key.1)))
            .role(Role::Button)
            .aria_label(label)
            .aria_description(Word::TagHint.shared(theme.lang))
            .tab_index(0).tab_stop(lively(cx))
            .w_full().h(px(TALL)).px(unit(10.0))
            .flex().items_center().gap(unit(5.0))
            .rounded(px(TALL / 2.0))
            .bg(colors.popup).border_1().border_color(colors.edge)
            .text_size(theme.text_size(Size::S)).text_color(colors.text)
            .cursor_pointer()
            .hover(move |style| style.border_color(over))
            .focus_visible(move |style| style.border_color(focus))
            .child(Icon::new(icon).size(Size::S).paint(Tone::Warn))
            .child(div().flex_1().min_w_0().truncate().child(title))
            .tip(Word::TagHint.shared(theme.lang), theme)
            .on_mouse_down(MouseButton::Left, cx.listener(move |island, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                island.tags.pressed = Some((press.clone(), event.position.y.into()));
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(move |island, event: &MouseUpEvent, window, cx| {
                cx.stop_propagation();
                island.tag_let_go(&let_go, event.position.y.into(), window, cx);
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|island, event: &MouseUpEvent, window, cx| {
                if let Some((key, _)) = island.tags.pressed.clone() {
                    island.tag_let_go(&key, event.position.y.into(), window, cx);
                }
            }))
            .on_click(cx.listener(move |island, click: &gpui::ClickEvent, window, cx| {
                if click.is_keyboard() {
                    cx.stop_propagation();
                    island.pull_tag(clicked.clone(), window, cx);
                }
            }))
            .on_a11y_action(gpui::accesskit::Action::Click, accessible)
            .on_key_down(cx.listener(move |island, event: &gpui::KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if !stroke.modifiers.modified() && matches!(stroke.key.as_str(), "up" | "delete" | "backspace") {
                    cx.stop_propagation();
                    island.put_off_tag(typed.clone(), window, cx);
                }
            }));
        Some(div().flex_none().w(px(wide)).flex().flex_col().items_center()
            .when(above, gpui::Styled::flex_col_reverse)
            .child(string)
            .child(body))
    }

    fn tag_let_go(&mut self, key: &Key, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pressed, from)) = self.tags.pressed.take() else { return };
        if pressed != *key {
            return;
        }
        let up = if self.put.stage().is_anchored_below() { y - from } else { from - y };
        if up >= PULL {
            self.put_off_tag(pressed, window, cx);
        } else {
            self.pull_tag(pressed, window, cx);
        }
    }
}
