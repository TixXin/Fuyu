use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    sync::Arc,
};

use app_kit::{Spec, Theme, icon::IconSource};
use app_shell_core::desktop::{MOST, cards::Cards, settings::DesktopSettings};
use app_shell_native::{Desk, Pixels, Screen, Seen};
use gpui::{AnyElement, AppContext, Entity, EntityId, IntoElement, TestAppContext, Window, div};

use super::*;
use crate::{
    Standing,
    board::Piece,
    desktop::{DesktopHost, Eyes},
    restoration::Runtime,
};

const SOURCE: &str = "@a/daily";
const SECOND: &str = "@a/zones";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Declared(Runtime),
    Off(Runtime),
    Withdrawn(Runtime, u32),
    Missing,
    Unknown,
    Updating,
}

struct Host {
    source: Rc<Cell<Source>>,
    target: Rc<Cell<u32>>,
    probes: Rc<Cell<usize>>,
    allowed: Rc<Cell<usize>>,
    deeds: RefCell<Vec<DesktopDeed>>,
}

impl DesktopHost for Host {
    fn widget(&self, _: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn menu_guard(&self, _: EntityId, plugin: &str, widget: &str, listed: bool) -> Option<MenuGuard> {
        assert_eq!((plugin, widget), (SOURCE, "sun"));
        let source = self.source.clone();
        let target = self.target.clone();
        let before = source.get();
        let other = target.get();
        if matches!(before, Source::Unknown | Source::Updating)
            || (listed && matches!(before, Source::Missing | Source::Withdrawn(..)))
        {
            return None;
        }
        let probes = self.probes.clone();
        let allowed = self.allowed.clone();
        Some(Box::new(move |action| {
            probes.set(probes.get() + 1);
            let now = source.get();
            let same = before == now || matches!((before, now),
                (Source::Declared(a), Source::Off(b)) | (Source::Off(a), Source::Declared(b)) if a == b
            );
            let enabled = before == now && matches!(before, Source::Declared(_));
            let valid = match action {
                MenuAction::Through(false) => same,
                MenuAction::Remove if !listed => same,
                MenuAction::Add { plugin, .. } if plugin.as_ref() == SECOND => {
                    enabled && other == target.get()
                }
                _ => enabled,
            };
            if valid {
                allowed.set(allowed.get() + 1);
            }
            valid
        }))
    }

    fn told(&self, deed: DesktopDeed, _: &mut App) {
        if !matches!(deed, DesktopDeed::Showing(_)) {
            self.deeds.borrow_mut().push(deed);
        }
    }
}

fn kind(plugin: &'static str, widget: &'static str, title: &'static str) -> WidgetKind {
    WidgetKind {
        plugin: plugin.into(),
        widget: widget.into(),
        title: title.into(),
        maker: Default::default(),
        icon: IconSource::Name("house".into()),
        sizes: Vec::new(),
        standing: Standing::Starting,
        settings: true,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Item<'a> {
    Group(&'a str, usize),
    Line,
    Size(&'a str, WidgetSize, bool),
    Add(&'a str, &'a str, &'a str),
    Lock(&'a str, bool),
    Through(&'a str, bool),
    Settings(&'a str),
    Remove(&'a str),
}

use Item::*;

fn inspect<'a>(
    rows: &'a [Row],
    commands: &'a Commands,
    items: &mut Vec<Item<'a>>,
    ids: &mut Vec<String>,
) {
    for row in rows {
        match row {
            Row::More { label, rows } => {
                assert!(!rows.is_empty());
                items.push(Group(label, rows.len()));
                inspect(rows, commands, items, ids);
            }
            Row::Line => items.push(Line),
            Row::Command { label, id, on, enabled } => {
                assert!(*enabled);
                ids.push(id.clone());
                let item = match (&commands.actions[id], on) {
                    (MenuAction::Size(size), Some(now)) => Size(label, *size, *now),
                    (MenuAction::Add { plugin, widget }, None) => Add(label, plugin, widget),
                    (MenuAction::Lock(next), Some(now)) if next != now => Lock(label, *next),
                    (MenuAction::Through(next), Some(now)) if next != now => Through(label, *next),
                    (MenuAction::Settings, None) => Settings(label),
                    (MenuAction::Remove, None) => Remove(label),
                    _ => panic!("菜单勾选状态与动作不符 {label}"),
                };
                items.push(item);
            }
        }
    }
}

struct Menu {
    desktop: Entity<Desktop>,
    host: Rc<Host>,
}

impl Menu {
    fn new(source: Source, cx: &mut TestAppContext) -> Self {
        let host = Rc::new(Host {
            source: Rc::new(Cell::new(source)),
            target: Rc::default(),
            probes: Rc::default(),
            allowed: Rc::default(),
            deeds: RefCell::default(),
        });
        let area = Pixels::new(0, 0, 1920, 1080);
        let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
        let eyes = Eyes {
            desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
            menu: Rc::new(|_, _, _| panic!("不应弹出系统菜单")),
            cursor: Rc::new(|| None),
            points: false,
        };
        let mut cards = Cards::default();
        for top in [16.0, 400.0] {
            let frame = Frame::new(16.0, top, 320.0, 176.0);
            cards.add(SOURCE, "sun", Default::default(), frame).unwrap();
        }
        cards.items[0].click_through = true;
        let desktop = cx.update(|cx| {
            app_kit::install(Theme::new(&Spec::default()), cx);
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            let desktop = cx.new(|cx| Desktop::new(host.clone(), eyes, cx));
            desktop.update(cx, |desktop, cx| {
                desktop.set_kinds(vec![kind(SECOND, "clock", "Clock")], cx);
                desktop.set(DesktopSettings { on: true, locked: false }, cards, cx);
            });
            desktop
        });
        cx.run_until_parked();
        Self { desktop, host }
    }

    fn offer(&self, kinds: Vec<WidgetKind>, cx: &mut TestAppContext) {
        cx.update(|cx| self.desktop.update(cx, |d, cx| d.set_kinds(kinds, cx)));
        cx.run_until_parked();
    }

    fn cards(&self, cx: &mut TestAppContext) -> Cards {
        cx.read(|cx| self.desktop.read(cx).cards().clone())
    }

    fn open(&self, card: &str, lang: Lang, expected: &[Item<'_>], cx: &mut TestAppContext) -> Vec<String> {
        let mut ids = Vec::new();
        self.host.probes.set(0);
        cx.update(|cx| self.desktop.update(cx, |desktop, cx| {
            let window = desktop.window_of(card).unwrap();
            let before = (desktop.settings(), desktop.cards().clone());
            let rows = desktop.rows(card, window, lang, cx);
            assert_eq!((desktop.settings(), desktop.cards().clone()), before);
            assert_eq!(desktop.size_for.is_some(), expected.iter().any(|item| matches!(item, Size(..))));
            if expected.is_empty() {
                assert!(rows.is_empty() && desktop.menu.is_none());
                return;
            }
            let commands = &desktop.menu.as_ref().unwrap().commands;
            let mut items = Vec::new();
            inspect(&rows, commands, &mut items, &mut ids);
            assert_eq!(items, expected);
            let visible: BTreeSet<_> = ids.iter().collect();
            assert_eq!(visible.len(), ids.len());
            assert_eq!(visible, commands.actions.keys().collect::<BTreeSet<_>>());
        }));
        cx.run_until_parked();
        assert!(self.host.deeds.borrow().is_empty());
        ids
    }

    fn pick(&self, id: &str, cx: &mut TestAppContext) -> (usize, Vec<DesktopDeed>) {
        let accepted = cx.update(|cx| self.desktop.update(cx, |desktop, cx| {
            let before = self.host.allowed.get();
            assert!(desktop.picked(id, cx));
            self.host.allowed.get() - before
        }));
        cx.run_until_parked();
        (accepted, self.host.deeds.take())
    }
}

const RESTORE_ZH: Item<'static> = Through("点穿此组件 #1 (按住 Shift 临时操作)", false);
const RESTORE_EN: Item<'static> = Through("Click through this widget #1 (Hold Shift to interact)", false);

#[test]
fn a_missing_panel_prevents_enabling_but_never_prevents_restoring() {
    let mut card = Card { id: "42".into(), ..Card::default() };
    let mut commands = Commands::default();
    let all = |_: &MenuAction| true;
    let restore = |action: &MenuAction| matches!(action, MenuAction::Through(false));
    assert!(commands.through_row(&card, false, &all, Lang::Zh).is_none());
    assert!(commands.through_row(&card, true, &restore, Lang::En).is_none());
    assert!(commands.actions.is_empty());
    assert!(matches!(
        commands.through_row(&card, true, &all, Lang::En),
        Some(Row::Command { id, label, on: Some(false), enabled: true })
            if label == "Click through this widget #42 (Hold Shift to interact)"
                && matches!(commands.actions[&id], MenuAction::Through(true))
    ));
    card.click_through = true;
    for supported in [false, true] {
        assert!(matches!(
            commands.through_row(&card, supported, &restore, Lang::Zh),
            Some(Row::Command { id, label, on: Some(true), enabled: true })
                if label == "点穿此组件 #42 (按住 Shift 临时操作)"
                    && matches!(commands.actions[&id], MenuAction::Through(false))
        ));
    }
}

fn recovery(source: Source, cx: &mut TestAppContext) {
    let menu = Menu::new(source, cx);
    let mut expected = menu.cards(cx);
    let old = menu.open("2", Lang::Zh, &[Remove("移除")], cx);
    menu.open("1", Lang::Zh, &[RESTORE_ZH, Line, Remove("移除")], cx);
    let current = menu.open("1", Lang::En, &[RESTORE_EN, Line, Remove("Remove")], cx);
    assert_eq!(menu.pick(&old[0], cx), (0, vec![]));
    assert_eq!(menu.pick(&format!("{}|extra", current[0]), cx), (0, vec![]));
    assert_eq!(menu.cards(cx), expected);

    assert!(expected.set_click_through("1", false));
    assert_eq!(menu.pick(&current[0], cx), (1, vec![DesktopDeed::Changed(expected.clone())]));
    assert_eq!(menu.pick(&current[0], cx), (0, vec![]));
    assert_eq!(menu.pick(&current[1], cx), (0, vec![]));
    assert_eq!(menu.cards(cx), expected);

    let remove = menu.open("2", Lang::En, &[Remove("Remove")], cx);
    expected.remove("2").unwrap();
    assert_eq!(menu.pick(&remove[0], cx), (1, vec![DesktopDeed::Changed(expected.clone())]));
    assert_eq!(menu.pick(&remove[0], cx), (0, vec![]));
    assert_eq!(menu.cards(cx), expected);
}

#[gpui::test]
fn a_missing_package_offers_only_recovery(cx: &mut TestAppContext) {
    recovery(Source::Missing, cx);
}

#[gpui::test]
fn rust_withdrawal_offers_only_recovery(cx: &mut TestAppContext) {
    recovery(Source::Withdrawn(Runtime::Rust, 1), cx);
}

#[gpui::test]
fn node_withdrawal_offers_only_recovery(cx: &mut TestAppContext) {
    recovery(Source::Withdrawn(Runtime::Node, 1), cx);
}

#[gpui::test]
fn a_declared_widget_keeps_its_order_and_only_the_latest_settings_request(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Declared(Runtime::Rust), cx);
    for runtime in [Runtime::Rust, Runtime::Node] {
        menu.host.source.set(Source::Declared(runtime));
        menu.offer(vec![kind(SOURCE, "sun", "天气")], cx);
        let old = menu.open("2", Lang::Zh, &[
            Group("大小", 4),
            Size("小", WidgetSize::S, false),
            Size("中", WidgetSize::M, true),
            Size("大", WidgetSize::L, false),
            Size("宽", WidgetSize::W, false),
            Group("添加组件", 1),
            Add("天气", SOURCE, "sun"),
            Line, Lock("锁定位置", true), Settings("组件设置"), Line, Remove("移除"),
        ], cx);
        menu.offer(vec![kind(SOURCE, "sun", "Weather")], cx);
        let current = menu.open("1", Lang::En, &[
            Group("Size", 4),
            Size("Small", WidgetSize::S, false),
            Size("Medium", WidgetSize::M, true),
            Size("Large", WidgetSize::L, false),
            Size("Wide", WidgetSize::W, false),
            Group("Add widget", 1),
            Add("Weather", SOURCE, "sun"),
            Line, Lock("Lock position", true), RESTORE_EN, Settings("Widget settings"), Line, Remove("Remove"),
        ], cx);
        assert_eq!(menu.pick(&old[6], cx), (0, vec![]));
        assert_eq!(menu.pick(&current[7], cx), (1, vec![DesktopDeed::Settings { id: "1".into() }]));
        assert_eq!(menu.pick(&current[7], cx), (0, vec![]));
    }
}

#[gpui::test]
fn a_disabled_declaration_does_not_grant_listed_removal(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Off(Runtime::Node), cx);
    for runtime in [Runtime::Rust, Runtime::Node] {
        menu.offer(vec![kind(SOURCE, "sun", "天气")], cx);
        for stale in [Source::Missing, Source::Withdrawn(runtime, 1)] {
            menu.host.source.set(stale);
            menu.open("1", Lang::Zh, &[], cx);
        }
        menu.host.source.set(Source::Off(runtime));
        menu.open("1", Lang::Zh, &[RESTORE_ZH], cx);
        menu.open("2", Lang::En, &[], cx);
        menu.offer(vec![kind(SECOND, "clock", "Clock")], cx);
        menu.open("1", Lang::En, &[RESTORE_EN, Line, Remove("Remove")], cx);
        menu.open("2", Lang::Zh, &[Remove("移除")], cx);
    }
}

#[gpui::test]
fn turning_off_the_same_package_still_allows_restoring_clicks(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Declared(Runtime::Node), cx);
    let mut expected = menu.cards(cx);
    menu.offer(vec![WidgetKind {
        sizes: vec![WidgetSize::M],
        settings: false,
        ..kind(SOURCE, "sun", "天气")
    }], cx);
    let rows = menu.open("1", Lang::Zh, &[
        Group("大小", 1), Size("中", WidgetSize::M, true),
        Group("添加组件", 1), Add("天气", SOURCE, "sun"),
        Line, Lock("锁定位置", true), RESTORE_ZH, Line, Remove("移除"),
    ], cx);
    menu.host.source.set(Source::Off(Runtime::Node));
    menu.offer(Vec::new(), cx);
    assert!(expected.set_click_through("1", false));
    assert_eq!(menu.pick(&rows[3], cx), (1, vec![DesktopDeed::Changed(expected)]));
    assert_eq!(menu.pick(&rows[3], cx), (0, vec![]));
}

#[gpui::test]
fn a_temporarily_unlisted_declaration_can_lock_and_add_but_must_recheck_the_target(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Declared(Runtime::Node), cx);
    let before = menu.cards(cx);
    let options = [
        Group("Add widget", 1), Add("Clock", SECOND, "clock"), Line,
        Lock("Lock position", true), Line, Remove("Remove"),
    ];
    let stale = menu.open("2", Lang::En, &options, cx);
    menu.host.target.set(1);
    assert_eq!(menu.pick(&stale[0], cx), (0, vec![]));
    assert_eq!(menu.cards(cx), before);
    let fresh = menu.open("2", Lang::En, &options, cx);
    let (accepted, deeds) = menu.pick(&fresh[0], cx);
    let after = menu.cards(cx);
    assert_eq!(after.items.len(), 3);
    assert_eq!(after.items[2].plugin, SECOND);
    assert_eq!(after.items[2].widget, "clock");
    assert_eq!((accepted, deeds), (1, vec![DesktopDeed::Changed(after)]));
    assert_eq!(menu.pick(&fresh[0], cx), (0, vec![]));

    menu.offer(Vec::new(), cx);
    let lock = menu.open("2", Lang::Zh, &[Lock("锁定位置", true), Line, Remove("移除")], cx);
    let locked = DesktopSettings { on: true, locked: true };
    assert_eq!(menu.pick(&lock[0], cx), (1, vec![DesktopDeed::Set(locked)]));
    menu.offer(vec![kind(SOURCE, "sun", "Weather")], cx);
    menu.open("2", Lang::En, &[
        Group("Add widget", 1), Add("Weather", SOURCE, "sun"), Line,
        Lock("Lock position", false), Settings("Widget settings"), Line, Remove("Remove"),
    ], cx);
}

#[gpui::test]
fn a_full_desktop_has_no_add_group_or_leading_separator(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Declared(Runtime::Rust), cx);
    menu.offer(vec![kind(SOURCE, "sun", "天气")], cx);
    let mut cards = menu.cards(cx);
    while cards.items.len() < MOST {
        cards.add(SECOND, "clock", Default::default(), Frame::default()).unwrap();
    }
    cx.update(|cx| menu.desktop.update(cx, |desktop, cx| {
        desktop.set(DesktopSettings { on: true, locked: true }, cards, cx);
    }));
    cx.run_until_parked();
    menu.open("2", Lang::Zh, &[
        Lock("锁定位置", false), Settings("组件设置"), Line, Remove("移除"),
    ], cx);
}

#[gpui::test]
fn a_reinstall_a_new_declaration_or_an_unavailable_owner_rejects_old_rows(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Missing, cx);
    let before = menu.cards(cx);
    for (runtime, other) in [(Runtime::Rust, Runtime::Node), (Runtime::Node, Runtime::Rust)] {
        let withdrawn = Source::Withdrawn(runtime, 1);
        for (from, to) in [
            (Source::Missing, withdrawn),
            (Source::Missing, Source::Declared(runtime)),
            (withdrawn, Source::Declared(runtime)),
            (withdrawn, Source::Withdrawn(runtime, 2)),
            (withdrawn, Source::Withdrawn(other, 1)),
            (withdrawn, Source::Missing),
            (withdrawn, Source::Unknown),
            (withdrawn, Source::Updating),
        ] {
            for index in [0, 1] {
                menu.host.source.set(from);
                let old = menu.open("1", Lang::Zh, &[RESTORE_ZH, Line, Remove("移除")], cx);
                menu.host.source.set(to);
                assert_eq!(menu.pick(&old[index], cx), (0, vec![]));
                menu.host.source.set(from);
                assert_eq!(menu.pick(&old[index], cx), (0, vec![]));
                assert_eq!(menu.cards(cx), before);
            }
        }
    }
    for blocked in [Source::Unknown, Source::Updating] {
        menu.host.source.set(Source::Missing);
        let old = menu.open("2", Lang::Zh, &[Remove("移除")], cx);
        menu.host.source.set(blocked);
        menu.open("1", Lang::En, &[], cx);
        menu.host.source.set(Source::Missing);
        assert_eq!(menu.pick(&old[0], cx), (0, vec![]));
    }
}

#[gpui::test]
fn opening_a_long_add_list_does_not_probe_the_host_per_candidate(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Declared(Runtime::Rust), cx);
    let names: Vec<_> = (0..64).map(|n| format!("zone-{n}")).collect();
    let probes = [1, names.len()].map(|count| {
        let offers = &names[..count];
        let kinds = offers.iter().map(|name| WidgetKind {
            widget: name.clone().into(),
            title: name.clone().into(),
            ..kind(SECOND, "clock", "Clock")
        }).collect();
        menu.offer(kinds, cx);
        let mut expected = vec![Group("Add widget", count)];
        expected.extend(offers.iter().map(|name| Add(name, SECOND, name)));
        expected.extend([Line, Lock("Lock position", true), Line, Remove("Remove")]);
        menu.open("2", Lang::En, &expected, cx);
        menu.host.probes.get()
    });
    assert_eq!(probes[0], probes[1]);
}

#[gpui::test]
fn a_recovery_row_expires_and_cannot_follow_a_changed_copy(cx: &mut TestAppContext) {
    let menu = Menu::new(Source::Withdrawn(Runtime::Rust, 1), cx);
    let mut cards = menu.cards(cx);
    let expired = menu.open("2", Lang::En, &[Remove("Remove")], cx);
    cx.executor().advance_clock(Duration::from_secs(121));
    assert_eq!(menu.pick(&expired[0], cx), (0, vec![]));
    assert_eq!(menu.cards(cx), cards);

    let old = menu.open("1", Lang::En, &[RESTORE_EN, Line, Remove("Remove")], cx);
    cards.items[0].revision += 1;
    cx.update(|cx| menu.desktop.update(cx, |desktop, cx| {
        desktop.set(desktop.settings(), cards.clone(), cx);
    }));
    assert_eq!(menu.pick(&old[0], cx), (0, vec![]));
    assert_eq!(menu.cards(cx), cards);
}
