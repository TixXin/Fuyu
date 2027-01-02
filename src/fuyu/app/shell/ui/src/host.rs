use std::{fmt, path::PathBuf, rc::Rc, sync::Arc};

use app_kit::{
    Amount, Tone, button::ButtonStyle, icon::IconSource, text::Span, time_text::Clock,
    timed_text::Sung,
};
use app_shell_core::{
    arbiter::{
        banner::{Banner, Closed},
        lane::Lane,
        outlet::Errand,
    },
    bar::{gestures::Gesture, lanes::Side},
    place::Position,
};
use gpui::{AnyElement, App, IntoElement, Pixels, SharedString, Size, Window, div};

mod answer;
mod card_keys;
mod pause;
mod reading;
mod trail;
pub use crate::island::trail::TrailTarget;
pub use answer::{AnswerCard, AnswerDisplay, AnswerOutcome, AnswerReceipt, AnswerReply, AnswerRequest, AnswerState, AnswerWait};
pub use card_keys::CardKeyTarget;
pub use card_keys::{CardKeyChanges, CardKeyStatus};
pub use pause::{PauseOutcome, PauseReceipt, PauseReply, PauseRequest};
pub use reading::BannerReading;
pub use trail::{TrailId, TrailReply, TrailSubmission};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    Ready,
    Starting,
    Stuck,
}

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub struct RetryAction {
    id: u64,
    run: Run,
}

impl RetryAction {
    pub fn new(id: u64, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { id, run: Rc::new(run) }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn run(&self, window: &mut Window, cx: &mut App) {
        (self.run)(window, cx);
    }
}

#[derive(Clone, Default)]
pub enum RetryOffer {
    #[default]
    Legacy,
    Unavailable,
    Ready(RetryAction),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub title: SharedString,
    pub icon: IconSource,
    pub rank: Option<i32>,
    pub height: Option<f64>,
    pub takes_files: bool,
    pub standing: Standing,
}

impl PageEntry {
    pub(crate) fn is_for_files(&self) -> bool {
        self.takes_files && self.standing != Standing::Stuck
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub pages: Vec<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CenterEntry {
    pub key: SharedString,
    pub plugin: SharedString,
}

#[derive(Clone, Debug)]
pub struct TrailEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub name: SharedString,
    pub icon: Option<IconSource>,
    pub text: SharedString,
    pub sung: Option<Sung>,
    pub time: Option<Clock>,
    pub progress: Option<Amount>,
    pub tone: Tone,
    pub lane: Lane,
    pub side: Side,
    pub center: bool,
    pub rank: u32,
    pub page: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub name: SharedString,
    pub icon: Option<IconSource>,
    pub spans: Vec<Span>,
    pub measure: SharedString,
    pub lane: Lane,
    pub lasts_ms: Option<f64>,
    pub revision: u64,
    pub page: Option<SharedString>,
}

#[derive(Clone)]
pub enum HoverCover {
    Key(SharedString),
    Image(Arc<gpui::RenderImage>),
}

impl fmt::Debug for HoverCover {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(key) => f.debug_tuple("Key").field(key).finish(),
            Self::Image(_) => f.write_str("Image(..)"),
        }
    }
}

impl PartialEq for HoverCover {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Key(one), Self::Key(two)) => one == two,
            (Self::Image(one), Self::Image(two)) => Arc::ptr_eq(one, two),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HoverButton {
    pub action: String,
    pub label: SharedString,
    pub name: SharedString,
    pub icon: Option<IconSource>,
    pub style: ButtonStyle,
    pub tone: Tone,
    pub busy: bool,
    pub disabled: bool,
    pub shortcut: SharedString,
    pub confirm: Option<SharedString>,
    pub delay_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HoverEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub revision: u64,
    pub press_id: Option<String>,
    pub title: SharedString,
    pub body: SharedString,
    pub badge: SharedString,
    pub cover: Option<HoverCover>,
    pub icon: Option<IconSource>,
    pub tone: Tone,
    pub lane: Lane,
    pub buttons: Vec<HoverButton>,
    pub urgent_ms: Option<f64>,
    pub has_action: bool,
    pub page: Option<SharedString>,
}

impl HoverEntry {
    pub fn body_press(&self) -> Option<Deed> {
        self.has_action.then(|| Deed::HoverPressed {
            key: self.key.clone(),
            action: self.press_id.clone(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub banner: Banner,
    pub icon: Option<IconSource>,
    pub tone: Tone,
    pub on: String,
    pub page: Option<SharedString>,
    pub head: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    PageSeen {
        key: SharedString,
        seen: bool,
    },
    Retry {
        plugin: SharedString,
    },
    TrailPressed {
        key: SharedString,
    },
    HoverSeen {
        keys: Vec<SharedString>,
    },
    HoverPressed {
        key: SharedString,
        action: Option<String>,
    },
    BannerPressed {
        plugin: String,
        id: String,
        action: String,
    },
    BannerShown {
        plugin: String,
        id: String,
    },
    BannerClosed {
        plugin: String,
        id: String,
        why: Closed,
    },
    LastPage {
        key: SharedString,
    },
    Toast(Errand),
    ToastOpened {
        plugin: String,
        id: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SizeChange {
    Page(String, app_shell_core::pages::size::PanelSize),
    Panel(app_shell_core::pages::size::PanelSize),
    BarWidth {
        mode: app_shell_core::bar::room::WidthMode,
        fixed: f64,
        extra: f64,
        percent: f64,
        target: Option<f64>,
    },
    BarItems(Vec<app_shell_core::bar::items::Placement>),
    BarVisibility {
        id: String,
        original: Vec<app_shell_core::bar::items::Placement>,
        offered: Vec<app_shell_core::bar::items::Offered>,
        proposed: Vec<app_shell_core::bar::items::Placement>,
    },
}

pub trait Host {
    fn visit_ended(&self) {}

    fn input_idle_ms(&self) -> Option<f64> {
        None
    }

    fn is_screen_locked(&self) -> bool {
        false
    }

    fn go_to_window(&self, _id: u64, _cx: &mut App) {}

    fn glance_page(&self, _page: usize, _room: Size<f32>, _window: &mut Window, _cx: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn glance_seen(&self, _page: Option<usize>, _cx: &mut App) {}

    fn glance_fits(&self, _room: Size<f32>, _cx: &mut App) {}

    fn arrange_glance(&self, _cx: &mut App) {}

    fn resized(&self, _change: SizeChange, _cx: &mut App) {}

    fn show_menu(&self, rows: Vec<app_shell_native::Row>, window: &mut Window, cx: &mut App) {
        crate::desktop::pop_up(rows, window, cx);
    }

    fn page(
        &self,
        page: &PageEntry,
        size: Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement;

    fn page_with_body(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> (AnyElement, bool) {
        (self.page(page, size, window, cx), true)
    }

    fn page_has_body(&self, page: &PageEntry) -> bool {
        page.standing == Standing::Ready
    }

    fn page_foot(&self, _page: &PageEntry, _window: &mut Window, _cx: &mut App) -> Option<AnyElement> {
        None
    }

    fn page_picture(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.page(page, size, window, cx)
    }

    fn page_retry(&self, _page: &PageEntry, _cx: &App) -> RetryOffer {
        RetryOffer::Legacy
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement;

    fn dismiss_action(&self, _banner: &Banner) -> Option<String> {
        None
    }

    fn inspect_banner(&self, _banner: &Banner, _action: &str, _cx: &mut App) -> bool {
        false
    }

    fn submit_answer(&self, _request: &AnswerRequest, _cx: &mut App) -> AnswerReply {
        AnswerReply::Unsupported
    }

    fn answer_status(&self, request: &AnswerRequest, _cx: &mut App) -> AnswerReceipt {
        request.receipt(AnswerOutcome::Unknown)
    }

    fn request_closed(&self, card: &AnswerCard, why: Closed, cx: &mut App) {
        self.told(Deed::BannerClosed {
            plugin: card.plugin().to_owned(),
            id: card.id().to_owned(),
            why,
        }, cx);
    }

    fn told(&self, deed: Deed, cx: &mut App);

    fn try_trail(&self, _target: &TrailTarget, _cx: &mut App) -> TrailReply {
        TrailReply::Rejected
    }

    fn submit_trail(&self, target: &TrailTarget, cx: &mut App) -> TrailSubmission {
        std::ops::ControlFlow::Break(self.try_trail(target, cx))
    }

    fn utc_offset_minutes(&self) -> i32;

    fn toggle_notices(&self, _cx: &mut App) {}

    fn read_notices_paused(&self, _cx: &mut App) -> gpui::Task<Option<bool>> {
        gpui::Task::ready(None)
    }

    fn set_notices_paused(&self, request: PauseRequest, _cx: &mut App) -> PauseReply {
        request.unavailable()
    }

    fn demoted(&self, _plugin: String, _demotion: app_shell_core::arbiter::attention::Demotion, _cx: &mut App) {}

    fn plugin_banner(&self, plugin: &str) -> bool {
        !plugin.is_empty()
    }

    fn settings_wanted(&self, _cx: &mut App) {}

    fn fresh_settings_wanted(&self, _cx: &mut App) {}

    fn update_wanted(&self, _cx: &mut App) {}

    fn page_order_wanted(&self, cx: &mut App) {
        self.settings_wanted(cx);
    }

    fn header(&self, _entry: &HeaderEntry, _window: &mut Window, _cx: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn headers_seen(&self, _keys: &[SharedString], _cx: &mut App) {}

    fn center(&self, _entry: &CenterEntry, _window: &mut Window, _cx: &mut App) -> Option<AnyElement> {
        None
    }

    fn center_seen(&self, _key: Option<&SharedString>, _cx: &mut App) {}

    fn line(
        &self,
        _key: &SharedString,
        _centered: bool,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyElement> {
        None
    }

    fn line_seen(&self, _key: Option<&SharedString>, _cx: &mut App) {}

    fn line_pressed(&self, _key: &SharedString, _cx: &mut App) {}

    fn line_over(&self, _key: &SharedString, _revision: u64, _cx: &mut App) {}

    fn banner_seen(&self, _visible: Option<(&str, &str)>, _cx: &mut App) {}

    fn banner_read(&self, _plugin: &str, _id: &str, _read: bool, _cx: &mut App) {}

    fn banner_reading(&self, _plugin: &str, _id: &str, _revision: u64, _cx: &App) -> BannerReading {
        BannerReading::Legacy
    }

    fn banner_read_for(
        &self,
        plugin: &str,
        id: &str,
        revision: u64,
        generation: u64,
        read: bool,
        cx: &mut App,
    ) {
        let state = self.banner_reading(plugin, id, revision, cx);
        if state.generation() == Some(generation) && (!read || state.ready()) {
            self.banner_read(plugin, id, read, cx);
        }
    }

    fn card_keys(&self, _keys: &[String], _cx: &mut App) {}

    fn card_targets(&self, targets: &[CardKeyTarget], keys_changed: bool, cx: &mut App) {
        if keys_changed {
            let keys = targets.iter().map(|target| target.key().to_owned()).collect::<Vec<_>>();
            self.card_keys(&keys, cx);
        }
    }

    fn card_key_status(&self, _target: &CardKeyTarget) -> Option<CardKeyStatus> {
        None
    }

    fn card_key_changes(&self) -> CardKeyChanges {
        Box::pin(futures::stream::empty())
    }

    fn bar_gesture(&self, _gesture: &Gesture, _cx: &mut App) {}

    fn position_kept(&self, _cx: &App) -> Option<Position> {
        None
    }

    fn position_changed(&self, _position: Option<&Position>, _cx: &mut App) {}

    fn takes_files(&self, _page: &SharedString, _cx: &App) -> bool {
        false
    }

    fn opens_beside(&self, _page: &str, _by_user: bool, _cx: &mut App) -> bool {
        false
    }

    fn escape(&self, _page: &SharedString, _cx: &mut App) -> bool {
        false
    }

    fn files_dropped(&self, _page: &SharedString, _paths: Vec<PathBuf>, _cx: &mut App) {}
}
