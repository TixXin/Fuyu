mod choice;

use std::{collections::HashMap, time::{Duration, Instant}};

use app_kit::{Theme, unit};
use app_shell_core::{
    bar::{line::LineSize, menu::{MenuItem, menu_rows}, room::WidthMode},
    place::{Notch, resize::{BarWidth, Grips, Handle, REACH, bar_width}},
    settings::{BAR_FIXED_RANGE, BarResize, IslandSettings},
};
use app_shell_native::{Outline, Row};
use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, CursorStyle, IntoElement, ParentElement,
    PathBuilder, Pixels, Point, SharedString, Styled, Subscription, Task, Window, canvas, div, fill,
    point, px, size,
};

use super::{Drag, Face, Hover, Island};
use crate::{SizeChange, bar::measured_plan, island::guides::label, outline::SHOULDER, words::Word};
use choice::{Choice, Items};

const MENU: &str = "island-bar|";
const MENU_LIFETIME: Duration = Duration::from_secs(120);
const LINE_AWAY: f32 = 5.0;
const LABEL_AWAY: f32 = 8.0;
const LABEL_HEIGHT: f32 = 26.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Original {
    pub(super) mode: WidthMode,
    pub(super) fixed: f64,
    pub(super) extra: f64,
    pub(super) percent: f64,
}

impl Original {
    pub(super) fn of(settings: &IslandSettings) -> Self {
        Self {
            mode: settings.bar_mode,
            fixed: settings.bar_fixed_width,
            extra: settings.bar_width_extra,
            percent: settings.bar_strip_percent,
        }
    }

    pub(super) fn matches(self, settings: &IslandSettings, target: Option<f64>) -> bool {
        let uses_fixed = self.mode == WidthMode::Fixed || target.is_some();
        settings.bar_mode == self.mode
            && (!uses_fixed || settings.bar_fixed_width == self.fixed)
            && (self.mode != WidthMode::Auto || settings.bar_width_extra == self.extra)
            && (self.mode != WidthMode::Strip || settings.bar_strip_percent == self.percent)
    }

    pub(super) fn change(self, target: Option<f64>) -> SizeChange {
        SizeChange::BarWidth {
            mode: self.mode,
            fixed: self.fixed,
            extra: self.extra,
            percent: self.percent,
            target,
        }
    }
}

pub(super) struct Menu {
    window: AnyWindowHandle,
    expires: Instant,
    commands: HashMap<String, Option<Choice>>,
    _watch: [Subscription; 2],
    _timeout: Task<()>,
}

impl Menu {
    fn current(&self, island: &Island, cx: &App) -> bool {
        cx.background_executor().now() < self.expires
            && island.window.get() == Some(self.window)
            && island.relay != Some(self.window)
    }

    fn refresh(island: &mut Island, cx: &App) {
        let Some(mut menu) = island.resize.bar_menu.take() else { return };
        if !menu.current(island, cx) {
            return;
        }
        if island.accepts_bar_menu(menu.window) {
            let items = Items::new(island);
            for command in menu.commands.values_mut() {
                command.take_if(|choice| !choice.current(island, items.as_ref()));
            }
        }
        island.resize.bar_menu = Some(menu);
    }

    fn pick(island: &mut Island, row: &str, cx: &App) -> Option<Choice> {
        let mut menu = island.resize.bar_menu.take_if(|menu| menu.commands.contains_key(row))?;
        if !menu.current(island, cx) || !cx.windows().contains(&menu.window) {
            return None;
        }
        menu.commands.remove(row)?
    }
}

fn upright(x: f32, top: f32, bottom: f32, width: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x - width / 2.0), px(top)), size(px(width), px((bottom - top).max(0.0))))
}

impl Island {
    pub(super) fn bar_pulls(&self) -> bool {
        self.face == Face::Bar && !self.grips_blocked() && self.bar_resizable()
    }

    fn bar_resizable(&self) -> bool {
        let stage = self.put.stage();
        !self.is_open()
            && self.settings.bar_resize != BarResize::Off
            && stage.side().is_none()
            && !stage.wants_taskbar()
            && self.lines.notch().is_none()
    }

    pub(super) fn pulls_bar(&self) -> bool {
        self.resize.pull.as_ref().is_some_and(|drag| drag.grips == Grips::Bar)
    }

    pub(super) fn bar_rim(&self) -> Option<Outline> {
        let shape = self.drawn.filter(|_| self.bar_pulls())?;
        let reach = REACH as f32;
        Some(Outline {
            left: shape.left - reach,
            top: shape.top,
            width: shape.width + 2.0 * reach,
            height: shape.height,
            ..Outline::default()
        })
    }

    pub(super) fn bar_end(&self, (x, y): (f64, f64), alt: bool) -> Option<(Handle, bool)> {
        let shape = self.drawn.filter(|_| self.bar_pulls())?;
        let at = (x - f64::from(shape.left), y - f64::from(shape.top));
        let size = (f64::from(shape.width), f64::from(shape.height));
        if !(0.0..size.1).contains(&at.1) {
            return None;
        }
        if (-REACH..0.0).contains(&at.0) {
            return Some((Handle::Left, true));
        }
        if (size.0..size.0 + REACH).contains(&at.0) {
            return Some((Handle::Right, true));
        }
        let inside = match self.settings.bar_resize {
            BarResize::Off => false,
            BarResize::Alt => alt,
            BarResize::Hover | BarResize::Hold => true,
        };
        Grips::Bar.hit(at, size).filter(|_| inside).map(|handle| (handle, false))
    }

    pub(super) fn bar_hover(&self, at: (f64, f64)) -> Hover {
        let outside = self.bar_end(at, false).filter(|(_, waits)| *waits);
        Hover { near: false, handle: outside.map(|(handle, _)| handle) }
    }

    pub(super) fn bar_around(&self) -> Option<Outline> {
        if self.face != Face::Bar {
            return None;
        }
        if self.pulls_bar() {
            let (window, scale) = (self.put.window(), self.put.scale() as f32);
            return Some(Outline {
                width: window.width as f32 / scale,
                height: window.height as f32 / scale,
                ..Outline::default()
            });
        }
        if self.resize.note.as_ref().is_some_and(|note| note.shown.target() > 0.0) {
            let shape = self.drawn?;
            let more = LABEL_AWAY + LABEL_HEIGHT;
            let up = if self.put.stage().is_anchored_below() { more } else { 0.0 };
            return Some(Outline { top: shape.top - up, height: shape.height + more, radii: [0.0; 4], flush: true, shoulder: 0.0, ..shape });
        }
        self.bar_rim().filter(|_| self.resize.ready(self.resize.hover).is_some())
    }

    pub(in crate::island) fn share_rim(&mut self) {
        let rim = self.bar_rim();
        if self.resize.rim == rim {
            return;
        }
        self.resize.rim = rim;
        if let Some(seat) = &self.seat {
            seat.panel.soon(move |panel| panel.nearby(rim));
        }
    }

    pub(in crate::island) fn measure_natural(
        &mut self,
        room: (f64, Option<Notch>),
        line: Option<LineSize>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.pulls_bar() {
            let fitting = IslandSettings { bar_mode: WidthMode::Auto, ..self.settings.clone() };
            self.resize.natural = Some(measured_plan(&self.trail, &fitting, room, (line, self.center.width), theme, window, cx).with_line.width);
        }
    }

    pub(super) fn pull_bar(&mut self, drag: &mut Drag, dx: f64) -> bool {
        let work = self.put.stage().work_room.map_or(self.room.width, |area| area.0);
        let (least, most) = BAR_FIXED_RANGE;
        let cap = ((work - 56.0) / self.settings.collapsed_scale).floor().clamp(least, most);
        drag.moved = true;
        match bar_width(drag.start.width + dx, self.resize.natural, (least, cap)) {
            BarWidth::Fitting => self.fit_bar(drag),
            BarWidth::Fixed(width) => {
                self.settings.bar_fixed_width = width;
                self.settings.bar_mode = WidthMode::Fixed;
                drag.change = Some(drag.bar.change(Some(width)));
            }
        }
        true
    }

    pub(super) fn fit_bar(&mut self, drag: &mut Drag) {
        self.settings.bar_mode = WidthMode::Auto;
        self.settings.bar_fixed_width = drag.bar.fixed;
        drag.change = Some(drag.bar.change(None));
    }

    pub(super) fn note_bar(&mut self, done: bool, cx: &mut Context<Self>) {
        self.resize.bar_noted = Some((self.settings.bar_mode, self.settings.bar_fixed_width));
        self.note_words(self.bar_words(&Self::theme(cx)), done, cx);
    }

    pub(super) fn bar_words(&self, theme: &Theme) -> SharedString {
        if self.settings.bar_mode == WidthMode::Fixed {
            format!("{} · {}", self.settings.bar_fixed_width, Word::BarFixed.text(theme.lang)).into()
        } else {
            Word::BarFits.shared(theme.lang)
        }
    }

    pub(in crate::island) fn bar_guides(&self, theme: &Theme, shape: Outline, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        if self.face != Face::Bar || self.is_open() {
            return None;
        }
        let held = self.resize.pull.as_ref().filter(|drag| drag.grips == Grips::Bar);
        let end = held.map(|drag| drag.held).or_else(|| self.resize.ready(self.resize.hover).filter(|_| self.bar_pulls()));
        let natural = held.filter(|drag| drag.moved).and(self.resize.natural);
        let note = self.resize.note.as_ref().map(|note| (note.words.clone(), note.shown.now(window, cx)));
        let note = note.filter(|(_, shown)| *shown > 0.0);
        if end.is_none() && note.is_none() {
            return None;
        }
        let fits = self.settings.bar_mode == WidthMode::Auto;
        let accent = theme.colors.accent;
        let scale = self.settings.collapsed_scale;
        let marks = canvas(|_, _, _| (), move |_, (), window, _| {
            let (left, right) = (shape.left, shape.left + shape.width);
            let bottom = shape.top + shape.height;
            if end.is_some() {
                window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
            }
            if let Some(end) = end.filter(|_| natural.is_none() || !fits) {
                let x = if end == Handle::Left { left - LINE_AWAY } else { right + LINE_AWAY };
                let mark = upright(x, shape.top + SHOULDER, bottom - LINE_AWAY, 2.0);
                window.paint_quad(fill(mark, accent).corner_radii(px(1.0)));
            }
            let Some(natural) = natural else { return };
            let half = (natural * scale) as f32 / 2.0;
            for x in [(left + right) / 2.0 - half, (left + right) / 2.0 + half] {
                let mut path = PathBuilder::stroke(px(1.5));
                if !fits {
                    path = path.dash_array(&[px(5.0), px(4.0)]);
                }
                path.move_to(point(px(x), px(shape.top)));
                path.line_to(point(px(x), px(bottom)));
                if let Ok(path) = path.build() {
                    window.paint_path(path, accent.opacity(if fits { 1.0 } else { 0.8 }));
                }
            }
        });
        let below = !self.put.stage().is_anchored_below();
        let words = note.map(|(words, shown)| {
            let top = if below { shape.top + shape.height + LABEL_AWAY } else { shape.top - LABEL_AWAY - LABEL_HEIGHT };
            div().absolute().top(px(top)).left(px(shape.left - shape.width)).w(px(3.0 * shape.width)).h(unit(LABEL_HEIGHT))
                .flex().justify_center().opacity(shown).child(label(words, theme))
        });
        Some(div().absolute().size_full().child(marks.absolute().size_full()).children(words).into_any_element())
    }

    fn menu_items(&self) -> Vec<MenuItem> {
        let offers = self.bar_offers_for(&self.settings.bar_items);
        self.trail.iter().zip(offers).map(|(entry, offered)| MenuItem {
            offered,
            owner: entry.plugin.to_string(),
            owner_name: String::new(),
            label: Some(entry.name.to_string()),
        }).collect()
    }

    fn accepts_bar_menu(&self, owner: AnyWindowHandle) -> bool {
        self.window.get() == Some(owner)
            && self.relay != Some(owner)
            && self.face == Face::Bar
            && self.wanted_face() == Face::Bar
            && !self.grips_blocked()
            && !self.resizing()
    }

    pub(super) fn open_bar_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = window.window_handle();
        if !self.accepts_bar_menu(owner) || self.painted(window).is_none() {
            return;
        }
        self.resize.bar_menu = None;
        let Some(round) = self.resize.bar_round.checked_add(1) else { return };
        self.resize.bar_round = round;
        let prefix = format!("{MENU}menu|{}|{}|{round}", cx.entity_id().as_u64(), owner.window_id().as_u64());
        let mut commands = HashMap::new();
        let mut command = |choice: Option<Choice>, label, on| {
            let id = format!("{prefix}|{}", commands.len());
            let enabled = choice.is_some();
            commands.insert(id.clone(), choice);
            Row::Command { id, label, on, enabled }
        };
        let theme = Self::theme(cx);
        let items = Items::new(self);
        let mut rows: Vec<Row> = menu_rows(&self.menu_items(), &self.settings.bar_items).into_iter()
            .map(|row| {
                let choice = items.as_ref().and_then(|items| items.visibility(self, row.id, row.shown));
                command(choice, row.name, Some(row.shown))
            })
            .collect();
        if !rows.is_empty() {
            rows.push(Row::Line);
        }
        if self.bar_pulls() {
            let fits = self.settings.bar_mode == WidthMode::Auto;
            rows.push(command(Some(Choice::width(self)), Word::BarWidthFits.text(theme.lang).to_owned(), Some(fits)));
        }
        rows.push(command(Some(Choice::Arrange), Word::ArrangeItems.text(theme.lang).to_owned(), None));
        rows.push(Row::Line);
        rows.push(command(Some(Choice::Settings), Word::Settings.text(theme.lang).to_owned(), None));
        let watch = cx.observe(&cx.entity(), |island, _, cx| Menu::refresh(island, cx));
        let cancel = cx.observe_keystrokes(move |island, event, window, _| {
            if window.window_handle() == owner && event.keystroke.key == "escape" {
                island.resize.bar_menu = None;
            }
        });
        self.resize.bar_menu = Some(Menu {
            window: owner,
            expires: cx.background_executor().now() + MENU_LIFETIME,
            commands,
            _watch: [watch, cancel],
            _timeout: cx.spawn(async move |island, cx| {
                cx.background_executor().timer(MENU_LIFETIME).await;
                drop(island.update(cx, |island, cx| Menu::refresh(island, cx)));
            }),
        });
        self.session.stand_down();
        self.close_peek(true);
        self.host.show_menu(rows, window, cx);
    }

    pub fn menu_picked(&mut self, row: &str, cx: &mut Context<Self>) -> bool {
        let Some(act) = row.strip_prefix(MENU) else { return false };
        let legacy = self.resize.bar_round == 0 && self.relay.is_none();
        let choice = if legacy { Choice::legacy(self, act, cx) } else { Menu::pick(self, row, cx) };
        if let Some(choice) = choice && choice.apply(self, legacy, cx) {
            self.sit(cx);
            cx.notify();
        }
        true
    }

    pub(in crate::island) fn spot_of_press(at: Point<Pixels>) -> (f64, f64) {
        (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)))
    }
}
