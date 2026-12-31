mod draft;
mod intake;
mod old;
mod page;
mod peek;
pub mod places;
mod region;
pub mod secrets;
mod serve;
mod stop;
mod widget;

use std::sync::Arc;

use fuyu_contracts_ai::codes;
use fuyu_contracts_ai::direction::{AUTO, normalize, swapped, with_source, with_target};
use fuyu_contracts_ai::translation::{Show, TranslationV1};
use fuyu_contracts_ai::translator::{Engine, Engines, Translate, Translated, TranslatorV1};
use fuyu_contracts_island::{IslandV1, Open, OpenWindow, Settings};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::column;
use fuyu_plugin::{Closed, Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_capture::pick::{Picked, ScreenPickV1};
use fuyu_system_image::ocr::OcrV1;
use fuyu_system_input::clipboard::ClipboardV1;
use fuyu_system_input::selection::Selection;
use serde::{Deserialize, Serialize};

use crate::draft::Draft;
use crate::intake::{Found, Reader};
use crate::peek::Peek;
use crate::region::Region;
use crate::stop::Stop;
pub use crate::widget::{WIDGET, WIDGET_INPUT};

pub const PAGE: &str = "main";
pub const WINDOW: &str = "window";
pub const HEADER: &str = "button";
pub const PEEK: &str = "peek";
pub const RESULT: &str = "result";
const POINTER: &str = "pointer";
const SERVICES: &str = "@fuyu/ai-services";
const JUST_OPENED_MS: u64 = 500;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Translation {
    direction: String,
    #[serde(default, skip_serializing_if = "old::is_false")]
    imported: bool,
    #[serde(skip)]
    direction_touched: bool,
    #[serde(skip)]
    opened_at: u64,
    #[serde(skip)]
    handed: bool,
    #[serde(skip)]
    draft: Draft,
    #[serde(skip)]
    peek: Peek,
    #[serde(skip)]
    region: Region,
    #[serde(skip)]
    widget: widget::Widget,
    #[serde(skip)]
    service: Service,
    #[serde(skip)]
    count: u64,
}

impl Default for Translation {
    fn default() -> Self {
        Self {
            direction: AUTO.to_owned(),
            imported: false,
            direction_touched: false,
            opened_at: 0,
            handed: false,
            draft: Draft::default(),
            peek: Peek::default(),
            region: Region::default(),
            widget: widget::Widget::default(),
            service: Service::default(),
            count: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Service {
    #[default]
    Unknown,
    Off,
    NotSetUp(Engine),
    Ready(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Trouble {
    Text(&'static str),
    Said(String),
    NotSetUp,
    Refused(String),
}

impl Trouble {
    fn of(failure: Failure) -> Self {
        match failure.code.as_str() {
            codes::NO_KEY => Self::NotSetUp,
            codes::EMPTY => Self::Text("nothing"),
            codes::TOO_LONG => Self::Text("tooLong"),
            Failure::NOT_READY => Self::Text("off"),
            code if codes::kind(code) == codes::Kind::Setup && !failure.message.is_empty() => Self::Refused(failure.message),
            code if (code.starts_with("translation.") || code.starts_with("net.")) && !failure.message.is_empty() => Self::Said(failure.message),
            Failure::TIMEOUT => Self::Text("slow"),
            _ => Self::Text("failed"),
        }
    }

    fn needs_the_settings(&self) -> bool {
        matches!(self, Self::NotSetUp | Self::Refused(_))
    }

    fn may_pass(&self) -> bool {
        matches!(self, Self::Said(_) | Self::NotSetUp | Self::Refused(_) | Self::Text("off" | "slow" | "failed" | "noSettings"))
    }

    fn say(&self, env: &Env) -> String {
        match self {
            Self::Text("noSettings") if env.system() == "macos" => env.t("say.noSettingsMac").to_owned(),
            Self::Text(key) => env.t(&format!("say.{key}")).to_owned(),
            Self::Said(message) | Self::Refused(message) => message.clone(),
            Self::NotSetUp => env.t("say.notSetUp").to_owned(),
        }
    }
}

#[derive(Default)]
struct Running {
    id: u64,
    stop: Stop,
}

type Answer = Option<Result<Translated, Failure>>;

#[derive(Serialize, Deserialize)]
pub enum Act {
    Typed,
    Submit,
    Translate,
    Source,
    Target,
    Swap,
    Paste,
    Copy,
    Clear,
    Take,
    Settings,
    Retry,
    HeaderOpen,
    WidgetTyped,
    WidgetSubmit,
    WidgetTranslate,
    WidgetCopy,
    WidgetOpen,
    #[serde(skip)]
    Filled(u64, bool, Found),
    #[serde(skip)]
    Answered(u64, Answer),
    #[serde(skip)]
    Copied(u64, Result<(), Failure>),
    #[serde(skip)]
    WidgetAnswered(u64, Answer),
    #[serde(skip)]
    WidgetCopied(u64, Result<(), Failure>),
    #[serde(skip)]
    Paused(u64, bool),
    #[serde(skip)]
    Changed,
    #[serde(skip)]
    Engines(Result<Engines, Failure>),
    #[serde(skip)]
    Instead(u64, Found),
    #[serde(skip)]
    Peeked(u64, Answer),
    #[serde(skip)]
    Opened(Result<u64, Failure>),
    #[serde(skip)]
    Picked(Picked),
    #[serde(skip)]
    Shown(Show),
    #[serde(skip)]
    SettingsOpened(Result<(), Failure>),
    #[serde(skip)]
    OldRead(Result<Option<old::Found>, Failure>),
    #[serde(skip)]
    Kept,
}

pub fn surface() -> Surface {
    Surface::page(PAGE)
}

pub fn window_surface() -> Surface {
    Surface::new(Point::Window, WINDOW)
}

pub fn header_surface() -> Surface {
    Surface::new(Point::Header, HEADER)
}

pub fn widget_surface() -> Surface {
    Surface::new(Point::Widget, WIDGET)
}

impl Translation {
    fn next(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    fn reader(cx: &Cx<Act>) -> Reader {
        Reader { clipboard: cx.service::<ClipboardV1>(), blob: cx.service::<BlobV1>(), ocr: cx.service::<OcrV1>() }
    }

    fn ask(&mut self, text: String, cx: &mut Cx<Act>, then: fn(u64, Answer) -> Act) -> Running {
        let running = Running { id: self.next(), stop: Stop::default() };
        let translator = cx.service::<TranslatorV1>();
        let request = Translate::new(text).with_direction(self.direction.clone()).with_choice(None);
        let id = running.id;
        let work = running.stop.until(async move { translator.translate(Caller::default(), request).await });
        cx.run(work, move |answer| then(id, answer));
        running
    }

    fn look_at_services(cx: &mut Cx<Act>) {
        let translator = cx.service::<TranslatorV1>();
        cx.run(async move { translator.engines(Caller::default(), ()).await }, Act::Engines);
    }

    fn services(&mut self, answer: Result<Engines, Failure>, cx: &mut Cx<Act>) {
        let service = match answer {
            Ok(engines) => match engines.engines.into_iter().find(|engine| engine.id == engines.chosen) {
                Some(engine) if engine.ready => Service::Ready(engine.id),
                Some(engine) => Service::NotSetUp(engine),
                None => Service::Unknown,
            },
            Err(failure) if failure.is(Failure::NOT_READY) => Service::Off,
            Err(failure) => {
                eprintln!("the AI services did not answer: {}", failure.code);
                Service::Unknown
            }
        };
        if service != self.service {
            let before = std::mem::replace(&mut self.service, service);
            self.service_changed(&before, cx);
        }
    }

    fn open_settings(&mut self, cx: &mut Cx<Act>) {
        self.keep_draft(cx);
        let island = cx.service::<IslandV1>();
        let whose = Settings::new().with_plugin(SERVICES.to_owned());
        cx.run(async move { island.settings(Caller::default(), whose).await }, Act::SettingsOpened);
    }

    pub(crate) fn show_where_it_opens(&mut self, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        if cx.setting::<String>("openIn") == WINDOW {
            self.handed = !cx.is_visible(&window_surface());
            let window = OpenWindow::new(WINDOW.to_owned()).with_at(None);
            cx.send(async move { island.open_window(Caller::default(), window).await });
        } else {
            cx.send(async move { island.open(Caller::default(), Open::new().with_page(PAGE.to_owned())).await });
        }
    }

    fn not_set_up(&self) -> bool {
        matches!(self.service, Service::NotSetUp(_))
    }
}

impl Plugin for Translation {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match (surface.point, surface.id.as_str()) {
            (Point::IslandPage, PAGE) | (Point::Window, WINDOW) => self.page(env),
            (Point::Header, HEADER) => self.header(env),
            (Point::Widget, WIDGET) => self.widget(env),
            _ => column(Vec::<Node>::new()).into(),
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.direction = normalize(&self.direction).to_owned();
        cx.watch(TranslatorV1::changed(), (), |()| Act::Changed);
        cx.watch(ScreenPickV1::picked(), (), Act::Picked);
        cx.provide::<TranslationV1>(Arc::new(serve::Server(cx.handle())));
        Self::look_at_services(cx);
        self.import(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if !visible {
            return;
        }
        match (surface.point, surface.id.as_str()) {
            (Point::IslandPage, PAGE) => {
                self.opened_at = cx.now_ms();
                self.opened(cx);
            }
            (Point::Window, WINDOW) => {
                if !std::mem::take(&mut self.handed) && !cx.is_visible(&crate::surface()) {
                    self.clear(cx);
                }
                self.opened(cx);
            }
            _ => {}
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, _cx: &mut Cx<Act>) {
        if matches!(id, PEEK | RESULT) && why != Closed::Withdrawn {
            self.peek.shown = false;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.wait_for_a_pause(cx);
        self.sync_hold(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "open" => {
                if cx.is_visible(&surface()) && cx.now_ms().saturating_sub(self.opened_at) > JUST_OPENED_MS {
                    let island = cx.service::<IslandV1>();
                    cx.send(async move { island.close(Caller::default(), ()).await });
                }
            }
            "selection" => {
                let Ok(Some(selection)) = cx.try_value::<Selection>() else { return };
                if selection == Selection::Unknown { return; }
                self.selected(selection, cx);
            }
            "region" => self.pick(cx),
            _ => {}
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Typed => self.typed(cx.value().unwrap_or_default(), cx),
            Act::Submit => {
                self.typed(cx.value().unwrap_or_default(), cx);
                self.translate(cx);
            }
            Act::Translate => self.translate(cx),
            Act::Source => self.turn(cx.value::<String>().map(|next| with_source(&self.direction, &next)), cx),
            Act::Target => self.turn(cx.value::<String>().map(|next| with_target(&self.direction, &next)), cx),
            Act::Swap => self.turn(swapped(&self.direction), cx),
            Act::Paste => self.fill(true, cx),
            Act::Copy => self.copy(cx),
            Act::Clear => self.clear(cx),
            Act::Take => {
                self.take(cx);
                self.show_where_it_opens(cx);
            }
            Act::Settings => self.open_settings(cx),
            Act::Retry => self.retry(cx),
            Act::HeaderOpen => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.open(Caller::default(), Open::new().with_page(PAGE.to_owned())).await });
            }
            Act::WidgetTyped => self.widget_typed(cx.value().unwrap_or_default()),
            Act::WidgetSubmit => {
                self.widget_typed(cx.value().unwrap_or_default());
                self.widget_translate(cx);
            }
            Act::WidgetTranslate => self.widget_translate(cx),
            Act::WidgetCopy => self.widget_copy(cx),
            Act::WidgetOpen => self.widget_open(cx),
            Act::Filled(id, by_hand, found) => self.filled(id, by_hand, found, cx),
            Act::Answered(id, answer) => self.answered(id, answer, cx),
            Act::Copied(id, result) => self.copied(id, &result),
            Act::WidgetAnswered(id, answer) => self.widget_answered(id, answer),
            Act::WidgetCopied(id, result) => self.widget_copied(id, &result),
            Act::Paused(id, over) => self.paused(id, over, cx),
            Act::Changed => Self::look_at_services(cx),
            Act::Engines(answer) => self.services(answer, cx),
            Act::Instead(id, found) => self.instead(id, found, cx),
            Act::Peeked(id, answer) => self.peeked(id, answer, cx),
            Act::Opened(opened) => self.covered(opened, cx),
            Act::Picked(picked) => self.picked(picked, cx),
            Act::Shown(show) => self.show_for_others(show, cx),
            Act::OldRead(found) => self.old_read(found),
            Act::SettingsOpened(Ok(())) | Act::Kept => {}
            Act::SettingsOpened(Err(failure)) => self.settings_stayed_shut(&failure),
        }
    }
}

fuyu_plugin::export!(Translation);
