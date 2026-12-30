use std::collections::BTreeSet;

use fuyu_contracts_island::{
    CloseWindow, IslandV1, OpenInstance, Settings, UpdateWindow, WindowBounds, WindowInfo,
};
use fuyu_contracts_plugins::own_settings::{OwnSettingsV1, Patch};
use fuyu_plugin::{
    Cx, Env, Failure, Node, Plugin, Point, SettingsContext, Surface, Texts, Watch,
    api::{BoxFuture, Caller, SettingsOptions, SettingsQuery},
    view::{Align, Size, Tone, button, column, row, text},
};
use fuyu_system_capture::screen::ScreenV1;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Deserialize, Serialize)]
enum Dock { A, B }

impl Dock {
    fn name(self) -> &'static str {
        match self { Self::A => "a", Self::B => "b" }
    }

    fn id(self) -> &'static str {
        match self { Self::A => "bar#a", Self::B => "bar#b" }
    }

    fn from_id(id: &str) -> Option<Self> {
        [Self::A, Self::B].into_iter().find(|dock| dock.id() == id)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
enum Request { Open, Move, Close }

#[derive(Default)]
struct Slot {
    live: bool,
    pending: Option<Request>,
    deferred: bool,
    serial: u64,
    position: Option<WindowBounds>,
    error: Option<(Request, String)>,
}

#[derive(Default, Deserialize, Serialize)]
struct DualDock {
    #[serde(skip)]
    slots: [Slot; 2],
    #[serde(skip)]
    screens: Option<Vec<String>>,
    #[serde(skip)]
    editing: bool,
    #[serde(skip)]
    panel_error: Option<String>,
    #[serde(skip)]
    interrupted: bool,
}

#[derive(Deserialize, Serialize)]
enum Act {
    Both,
    Run(Dock, Request),
    CloseHere,
    Settings,
    Follow,
    Done(Dock, Request, u64, Result<(), Failure>),
    Edited(Result<(), Failure>),
    Changed(WindowInfo),
    Screens(Vec<String>),
}

impl Slot {
    fn request(&mut self, dock: Dock, op: Request, cx: &mut Cx<Act>) {
        if matches!(self.pending, Some(Request::Open | Request::Close)) {
            self.deferred |= op == Request::Move;
            return;
        }
        if (op == Request::Open && self.pending.is_some()) || (op != Request::Open && !self.live) {
            return;
        }
        self.serial += 1;
        self.pending = Some(op);
        self.error = None;
        let serial = self.serial;
        let island = cx.service::<IslandV1>();
        cx.run(async move {
            let caller = Caller::default();
            match op {
                Request::Open => {
                    let open = OpenInstance { window: "bar".into(), instance: Some(dock.name().into()), at: None };
                    island.open_instance(caller, open).await
                }
                Request::Move => {
                    let update = UpdateWindow { id: dock.id().into(), ..Default::default() };
                    island.update_window(caller, update).await
                }
                Request::Close => island.close_window(caller, CloseWindow::new(dock.id().into())).await,
            }
        }, move |result| Act::Done(dock, op, serial, result));
    }

    fn closed(&mut self) {
        self.live = false;
        self.position = None;
        self.deferred = false;
        self.pending = None;
    }

    fn finish(&mut self, dock: Dock, op: Request, serial: u64, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        if serial != self.serial { return; }
        if self.pending.take().is_none() {
            if op == Request::Open && let Err(error) = result {
                self.error = Some((op, error.code));
            }
            return;
        }
        match result {
            Ok(()) if op == Request::Close => self.closed(),
            Ok(()) => self.live = true,
            Err(error) => {
                if error.is(Failure::NOT_FOUND) { self.closed(); }
                self.error = Some((op, error.code));
            }
        }
        if std::mem::take(&mut self.deferred) && self.live {
            self.request(dock, Request::Move, cx);
        }
    }
}

impl Plugin for DualDock {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(IslandV1::window_changed(), (), Act::Changed);
        cx.watch(ScreenV1::displays(), (), |list| {
            Act::Screens(list.displays.into_iter().map(|d| d.id).collect())
        });
    }

    fn watch_failed(&mut self, _: Watch, _: Failure, _: bool, _: &mut Cx<Act>) {
        self.interrupted = true;
    }

    fn events_missed(&mut self, _: Watch, _: u64, _: u64, _: &mut Cx<Act>) {
        self.interrupted = true;
    }

    fn settings_options(
        &self, query: SettingsQuery, cx: SettingsContext<'_, Act>,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        let screen = cx.service::<ScreenV1>();
        Box::pin(async move {
            if query.options_from != "screens" || !matches!(query.key.as_str(), "screen" | "b_screen") {
                return Err(Failure::new(Failure::UNSUPPORTED, "settings.options"));
            }
            let list = screen.displays(Caller::default(), ()).await?;
            let mut items = vec![json!({ "value": "primary", "zh": "跟随主屏", "en": "Follow primary" })];
            let mut seen = BTreeSet::from(["primary".to_owned()]);
            for d in list.displays {
                if d.id.is_empty() || !seen.insert(d.id.clone()) { continue; }
                let label = format!("{} · {}×{}", d.id, d.bounds.width, d.bounds.height);
                items.push(json!({ "value": d.id, "zh": label, "en": label }));
            }
            Ok(SettingsOptions { key: query.key, items })
        })
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let shared = cx.setting_changed("screen");
        if shared {
            self.slots[Dock::A as usize].request(Dock::A, Request::Move, cx);
        }
        if cx.setting_changed("b_screen") || (shared && override_id(cx).is_none()) {
            self.slots[Dock::B as usize].request(Dock::B, Request::Move, cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Both => {
                for dock in [Dock::A, Dock::B] {
                    self.slots[dock as usize].request(dock, Request::Open, cx);
                }
            }
            Act::Run(dock, op) => self.slots[dock as usize].request(dock, op, cx),
            Act::CloseHere => {
                if let Some(dock) = cx.surface().and_then(|s| Dock::from_id(&s.id)) {
                    self.slots[dock as usize].request(dock, Request::Close, cx);
                }
            }
            Act::Done(dock, op, serial, result) => self.slots[dock as usize].finish(dock, op, serial, result, cx),
            Act::Changed(info) => {
                let Some(dock) = Dock::from_id(&info.id) else { return };
                let slot = &mut self.slots[dock as usize];
                if info.closed {
                    if slot.live || slot.pending != Some(Request::Open) { slot.closed(); }
                } else {
                    slot.live = true;
                    slot.position = Some(info.bounds);
                }
            }
            Act::Screens(ids) => self.screens = Some(ids),
            Act::Settings | Act::Follow => {
                if self.editing { return; }
                self.editing = true;
                self.panel_error = None;
                if matches!(act, Act::Follow) {
                    let own = cx.service::<OwnSettingsV1>();
                    let patch = Patch::new().reset(cx.settings(), "b_screen");
                    cx.run(async move { own.patch(Caller::default(), patch).await }, Act::Edited);
                } else {
                    let island = cx.service::<IslandV1>();
                    cx.run(async move { island.settings(Caller::default(), Settings::new()).await }, Act::Edited);
                }
            }
            Act::Edited(result) => {
                self.editing = false;
                self.panel_error = result.err().map(|error| error.code);
            }
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Window {
            let Some(dock) = Dock::from_id(&surface.id) else { return text(&surface.id).into() };
            let frame = env.frame();
            let size = format!("{}×{}", frame.width, frame.height);
            if frame.width < 230 || frame.height < 46 {
                return button(format!("{} · {size}", env.t(close_key(dock)))).on(Act::CloseHere).into();
            }
            let label = format!("{} · {size}", env.t(dock.name()));
            return row([
                Node::from(text(label).bold()),
                button(env.t(close_key(dock))).ghost().on(Act::CloseHere).into(),
            ]).align(Align::Between).padded().into();
        }
        let mut rows = vec![
            Node::from(row([
                button(env.t("both")).primary().disabled(self.slots.iter().any(|s| s.pending.is_some())).on(Act::Both),
                button(env.t("settings")).disabled(self.editing).on(Act::Settings),
                button(env.t("follow")).disabled(self.editing || override_id(env).is_none()).on(Act::Follow),
            ]).wrap()),
            text(env.t("overlap")).dim().size(Size::S).into(),
        ];
        if let Some(code) = &self.panel_error { rows.push(problem(env, code)); }
        if self.interrupted { rows.push(text(env.t("watch")).tone(Tone::Warn).into()); }
        for dock in [Dock::A, Dock::B] {
            rows.push(self.card(dock, env));
        }
        column(rows).into()
    }
}

fn override_id(env: &Env) -> Option<&str> {
    env.settings().get("b_screen").and_then(Value::as_str)
}

fn close_key(dock: Dock) -> &'static str {
    match dock { Dock::A => "close_a", Dock::B => "close_b" }
}

fn problem(env: &Env, code: &str) -> Node {
    let key = match code {
        "busy" => "busy",
        "bad-params" => "invalid",
        "not-found" => "missing",
        "not-ready" => "unready",
        "conflict" => "conflict",
        "cancelled" => "cancelled",
        "unsupported" => "unsupported",
        _ => "failed",
    };
    text(format!("{} · {code}", env.t(key))).tone(Tone::Warn).into()
}

impl DualDock {
    fn card(&self, dock: Dock, env: &Env) -> Node {
        let slot = &self.slots[dock as usize];
        let shared = env.settings().get("screen").and_then(Value::as_str).unwrap_or("primary");
        let (source, target) = match (dock, override_id(env)) {
            (Dock::B, Some(id)) => ("override", id),
            _ => ("default", shared),
        };
        let mut label = (if target == "primary" { env.t("primary") } else { target }).to_owned();
        if target != "primary" && self.screens.as_ref().is_some_and(|ids| !ids.contains(&label)) {
            label.push_str(&format!(" · {}", env.t("offline")));
        }
        let open = match (dock, slot.live) {
            (Dock::A, false) => "open_a",
            (Dock::B, false) => "open_b",
            (Dock::A, true) => "find_a",
            (Dock::B, true) => "find_b",
        };
        let mut buttons = vec![
            button(env.t(open)).disabled(slot.pending.is_some()).on(Act::Run(dock, Request::Open)),
            button(env.t(close_key(dock))).ghost()
                .disabled(!slot.live || matches!(slot.pending, Some(Request::Open | Request::Close)))
                .on(Act::Run(dock, Request::Close)),
        ];
        let status = match slot.pending {
            Some(Request::Open) => "opening",
            Some(Request::Move) => "moving",
            Some(Request::Close) => "closing",
            None if slot.live => "accepted",
            None => "closed",
        };
        let receipt = if let Some((op, code)) = &slot.error {
            if slot.live && *op == Request::Move {
                buttons.push(button(env.t("retry")).on(Act::Run(dock, Request::Move)));
            }
            problem(env, code)
        } else {
            text(env.t(status)).into()
        };
        let header = row([
            Node::from(text(format!("{} · {}", env.t(dock.name()), dock.id())).bold()),
            row(buttons).wrap().into(),
        ]).align(Align::Between).wrap();
        let mut details = vec![receipt];
        if slot.live {
            let unit = if env.system() == "macos" { "pt" } else { "px" };
            let position = match slot.position {
                Some(p) => format!("{} · ({}, {}) {unit}", env.t("position"), p.x, p.y),
                None => env.t("unknown").to_owned(),
            };
            details.push(text(position).dim().size(Size::S).into());
        }
        column([
            Node::from(header),
            text(format!("{} · {label}", env.t(source))).into(),
            row(details).wrap().into(),
        ]).gap(Size::Xs).card().into()
    }
}

fuyu_plugin::export!(DualDock);
