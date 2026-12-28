use std::{collections::BTreeMap, time::{Duration, Instant}};

use app_kit::Lang;
use app_shell_core::{
    board::size::WidgetSize,
    desktop::{
        GAP,
        arrange::cleared,
        cards::Card,
        fit::{fit, usual},
        frame::Frame,
        plan::on,
    },
};
use app_shell_native::Row;
use gpui::{AnyWindowHandle, App, Context};

use super::{Desktop, DesktopDeed, MenuAction, MenuGuard, words::Word};
use crate::board::WidgetKind;

const OURS: &str = "desktop|menu|";
const MENU_LIFETIME: Duration = Duration::from_secs(120);

const fn size_name(size: WidgetSize) -> Word {
    match size {
        WidgetSize::S => Word::Small,
        WidgetSize::M => Word::Medium,
        WidgetSize::L => Word::Large,
        WidgetSize::W => Word::Wide,
    }
}

#[derive(Default)]
struct Commands {
    prefix: String,
    actions: BTreeMap<String, MenuAction>,
}

impl Commands {
    fn row(&mut self, action: MenuAction, label: String, on: Option<bool>) -> Row {
        let id = format!("{}|{}", self.prefix, self.actions.len());
        self.actions.insert(id.clone(), action);
        Row::Command { id, label, on, enabled: true }
    }

    fn through_row(&mut self, card: &Card, supported: bool, lang: Lang) -> Option<Row> {
        if !supported && !card.click_through {
            return None;
        }
        let title = Word::ClickThrough.text(lang);
        let help = Word::HoldShift.text(lang);
        Some(self.row(
            MenuAction::Through(!card.click_through),
            format!("{title} #{} ({help})", card.id),
            Some(card.click_through),
        ))
    }
}

pub(super) struct Open {
    round: u64,
    window: AnyWindowHandle,
    card: Card,
    listed: bool,
    locked: bool,
    expires: Instant,
    guard: MenuGuard,
    commands: Commands,
}

impl Open {
    fn current(&self, desktop: &Desktop, cx: &App) -> bool {
        let original = &self.card;
        let Some(card) = desktop.cards.get(&original.id) else { return false };
        self.round == desktop.menu_round
            && cx.background_executor().now() < self.expires
            && desktop.is_awake()
            && desktop.window_of(&card.id) == Some(self.window)
            && desktop.settings.locked == self.locked
            && original.plugin == card.plugin
            && original.widget == card.widget
            && original.revision == card.revision
            && original.settings == card.settings
            && original.click_through == card.click_through
            && original.frame.width == card.frame.width
            && original.frame.height == card.frame.height
    }

    fn accepts(&self, desktop: &Desktop, action: &MenuAction, cx: &App) -> bool {
        if !self.current(desktop, cx) || !cx.windows().contains(&self.window) {
            return false;
        }
        let kind = desktop.kind(&self.card.plugin, &self.card.widget);
        if self.listed != kind.is_some() && !(self.listed && matches!(action, MenuAction::Through(false))) {
            return false;
        }
        let offered = match action {
            MenuAction::Size(size) => {
                !self.locked && desktop.size_for == Some(self.window)
                    && kind.is_some_and(|k| k.offered().contains(size))
            }
            MenuAction::Add { plugin, widget } => {
                !desktop.cards.is_full() && desktop.kind(plugin, widget).is_some()
            }
            MenuAction::Through(true) => kind.is_some() && desktop.can_pass_through(&self.card.id),
            MenuAction::Settings => kind.is_some_and(|k| k.settings),
            MenuAction::Through(false) | MenuAction::Lock(_) | MenuAction::Remove => true,
        };
        offered && (self.guard)(action)
    }

    fn settings(self, cx: &mut Context<Desktop>) {
        let desktop = cx.weak_entity();
        cx.defer(move |cx| {
            let Some(desktop) = desktop.upgrade() else { return };
            let desktop = desktop.read(cx);
            if self.accepts(desktop, &MenuAction::Settings, cx) {
                let host = desktop.host.clone();
                host.told(DesktopDeed::Settings { id: self.card.id.into() }, cx);
            }
        });
    }
}

impl Desktop {
    pub(super) fn expire_menu(&mut self, cx: &App) {
        if self.menu.as_ref().is_some_and(|open| !open.current(self, cx)) {
            self.menu = None;
            self.size_for = None;
        }
    }

    pub(super) fn rows(
        &mut self,
        card: &str,
        window: AnyWindowHandle,
        lang: Lang,
        cx: &Context<Self>,
    ) -> Vec<Row> {
        if !self.is_awake() || self.window_of(card) != Some(window) {
            return Vec::new();
        }
        self.hold.take_if(|hold| hold.now.id == card);
        self.menu = None;
        self.size_for = None;
        let Some(round) = self.menu_round.checked_add(1) else { return Vec::new() };
        self.menu_round = round;
        let Some(found) = self.cards.get(card) else { return Vec::new() };
        let kind = self.kind(&found.plugin, &found.widget);
        let owner = cx.entity_id();
        let Some(guard) = self.host.menu_guard(owner, &found.plugin, &found.widget, kind.is_some()) else {
            return Vec::new();
        };
        let mut commands = Commands {
            prefix: format!("{OURS}{}|{round}", owner.as_u64()),
            actions: BTreeMap::new(),
        };
        let mut rows = Vec::new();
        let target = (!self.settings.locked && kind.is_some()).then_some(window);
        if let Some(kind) = kind.filter(|_| target.is_some()) {
            let now = fit(&found.frame, kind.offered()).size;
            let sizes = kind.offered().iter().map(|size| {
                let is_now = *size == now && usual(now) == (found.frame.width, found.frame.height);
                let label = size_name(*size).text(lang).to_owned();
                commands.row(MenuAction::Size(*size), label, Some(is_now))
            });
            rows.push(Row::More {
                label: Word::Size.text(lang).to_owned(),
                rows: sizes.collect(),
            });
        }
        let is_full = self.cards.is_full();
        let adds = self.kinds.iter().filter(|_| !is_full).map(|kind| {
            let action = MenuAction::Add { plugin: kind.plugin.clone(), widget: kind.widget.clone() };
            commands.row(action, kind.title.to_string(), None)
        });
        rows.push(Row::More {
            label: Word::Add.text(lang).to_owned(),
            rows: adds.collect(),
        });
        rows.push(Row::Line);
        rows.push(commands.row(
            MenuAction::Lock(!self.settings.locked),
            Word::Lock.text(lang).to_owned(),
            Some(self.settings.locked),
        ));
        rows.extend(commands.through_row(found, self.can_pass_through(card), lang));
        if kind.is_some_and(|kind| kind.settings) {
            let label = Word::Settings.text(lang).to_owned();
            rows.push(commands.row(MenuAction::Settings, label, None));
        }
        rows.push(Row::Line);
        let label = Word::Remove.text(lang).to_owned();
        rows.push(commands.row(MenuAction::Remove, label, None));
        self.menu = Some(Open {
            round,
            window,
            card: found.clone(),
            listed: kind.is_some(),
            locked: self.settings.locked,
            expires: cx.background_executor().now() + MENU_LIFETIME,
            guard,
            commands,
        });
        self.size_for = target;
        rows
    }

    pub fn picked(&mut self, row: &str, cx: &mut Context<Self>) -> bool {
        if !row.starts_with(OURS) {
            return false;
        }
        let Some(action) = self.menu.as_mut().and_then(|open| open.commands.actions.remove(row)) else {
            return true;
        };
        let Some(open) = self.menu.take() else { return true };
        let accepted = open.accepts(self, &action, cx);
        self.size_for = None;
        if !accepted {
            return true;
        }
        let card = &open.card.id;
        match action {
            MenuAction::Size(size) => self.resize(card, size, cx),
            MenuAction::Add { plugin, widget } => {
                if let Some(spot) = self.spots.iter().find(|spot| spot.id == *card) {
                    self.add(&plugin, &widget, Some(spot.ground), cx);
                }
            }
            MenuAction::Lock(locked) => {
                self.settings.locked = locked;
                self.hold = None;
                self.tell(DesktopDeed::Set(self.settings), cx);
                self.sync(cx);
            }
            MenuAction::Through(on) => self.click_through(card, on, cx),
            MenuAction::Settings => open.settings(cx),
            MenuAction::Remove => self.remove(card, cx),
        }
        true
    }

    fn resize(&mut self, card: &str, size: WidgetSize, cx: &mut Context<Self>) {
        let Some(spot) = self.spots.iter().find(|spot| spot.id == card) else {
            return;
        };
        let (width, height) = usual(size);
        let wanted = Frame::new(spot.frame.left, spot.frame.top, width, height);
        let ground = &self.grounds[spot.ground];
        let others = on(&self.spots, spot.ground, Some(card));
        let Some(frame) = cleared(wanted, &others, ground.canvas(), GAP) else {
            return;
        };
        if self.cards.put(card, ground.home(), frame) {
            self.changed(cx);
        }
    }

    pub(super) fn kind(&self, plugin: &str, widget: &str) -> Option<&WidgetKind> {
        self.kinds
            .iter()
            .find(|kind| kind.plugin == plugin && kind.widget == widget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_panel_prevents_enabling_but_never_prevents_restoring() {
        let mut card = Card { id: "42".into(), ..Card::default() };
        let mut commands = Commands::default();
        assert!(commands.through_row(&card, false, Lang::Zh).is_none());
        assert!(matches!(
            commands.through_row(&card, true, Lang::En),
            Some(Row::Command { label, on: Some(false), enabled: true, .. })
                if label.contains("#42") && label.contains("Shift")
        ));
        card.click_through = true;
        for supported in [false, true] {
            assert!(matches!(
                commands.through_row(&card, supported, Lang::Zh),
                Some(Row::Command { label, on: Some(true), enabled: true, .. })
                    if label.contains("#42") && label.contains("点穿")
            ));
        }
    }
}
