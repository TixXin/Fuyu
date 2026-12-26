pub mod model;
mod view;

use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Action, IconSource, Level, Tone, Trail};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Surface, Texts, Watch};
use fuyu_system_capture::screen::{BrightnessState, ScreenV1, SetBrightness};
use fuyu_system_desktop::accessibility::{AccessibilityV1, Focused};
use fuyu_system_integration::shell::{HideOsd, Open, ShellIntegrationV1};
use fuyu_system_machine::device::{Cause, DeviceV1, InUse, LockState, SetLock};
use fuyu_system_sound::audio::{AudioV1, SetVolume, Volume};
use serde::{Deserialize, Serialize};

use crate::model::caps::{self, Config, Mode, Source};
use crate::model::device::{self, Device, Holders};
use crate::model::levels::{self, BRIGHTNESS_SETTLE_MS, Change, Hold, Levels, VOLUME_SETTLE_MS};

pub const LEVELS: &str = "levels";
pub const CAPS_BANNER: &str = "caps-lock";
pub const CAPS_BADGE: &str = "caps-badge";
pub const CAPS_PASSWORD: &str = "caps-password";
pub const DEVICE_USE: &str = "device-use";

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Indicators {
    #[serde(skip)]
    levels: Levels,
    #[serde(skip)]
    volume_seen: Option<(u8, bool)>,
    #[serde(skip)]
    brightness_seen: Option<u8>,
    #[serde(skip)]
    brightness_settable: bool,
    #[serde(skip)]
    problem: String,
    #[serde(skip)]
    volume_hold: Hold,
    #[serde(skip)]
    brightness_hold: Hold,
    #[serde(skip)]
    drag_from: u8,
    #[serde(skip)]
    caps_on: bool,
    #[serde(skip)]
    in_password: bool,
    #[serde(skip)]
    focus_watch: Option<Watch>,
    #[serde(skip)]
    holders: Holders,
    #[serde(skip)]
    osd_hidden: bool,
    #[serde(skip)]
    widget_visible: bool,
    #[serde(skip)]
    volume_watch: Option<Watch>,
    #[serde(skip)]
    brightness_watch: Option<Watch>,
    #[serde(skip)]
    caps_watch: Option<Watch>,
    #[serde(skip)]
    num_watch: Option<Watch>,
    #[serde(skip)]
    use_watch: Option<Watch>,
}

impl Default for Indicators {
    fn default() -> Self {
        Self {
            levels: Levels::default(),
            volume_seen: None,
            brightness_seen: None,
            brightness_settable: false,
            problem: String::new(),
            volume_hold: Hold::new(VOLUME_SETTLE_MS),
            brightness_hold: Hold::new(BRIGHTNESS_SETTLE_MS),
            drag_from: 0,
            caps_on: false,
            in_password: false,
            focus_watch: None,
            holders: Holders::default(),
            osd_hidden: false,
            widget_visible: false,
            volume_watch: None,
            brightness_watch: None,
            caps_watch: None,
            num_watch: None,
            use_watch: None,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    #[serde(skip)]
    Volume(Volume),
    #[serde(skip)]
    Brightness(BrightnessState),
    #[serde(skip)]
    Caps(LockState),
    #[serde(skip)]
    Num(LockState),
    #[serde(skip)]
    InUse(InUse),
    SlideVolume,
    SlideBrightness,
    PrivacyCamera,
    PrivacyMicrophone,
    #[serde(skip)]
    Focus(Option<Focused>),
    CapsOff,
}

fn percent(level: f64) -> u8 {
    level.round().clamp(0.0, 100.0) as u8
}

fn follow(slot: &mut Option<Watch>, wanted: bool, cx: &mut Cx<Act>, open: impl FnOnce(&mut Cx<Act>) -> Watch) -> bool {
    match (slot.take(), wanted) {
        (Some(watch), true) => *slot = Some(watch),
        (Some(watch), false) => {
            cx.unwatch(watch);
            return true;
        }
        (None, true) => *slot = Some(open(cx)),
        (None, false) => {}
    }
    false
}

fn privacy_page(device: Device, system: &str) -> &'static str {
    match (system, device) {
        ("macos", Device::Camera) => "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera",
        ("macos", Device::Microphone) => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        (_, Device::Camera) => "ms-settings:privacy-webcam",
        (_, Device::Microphone) => "ms-settings:privacy-microphone",
    }
}

fn open_privacy(device: Device, cx: &mut Cx<Act>) {
    let target = privacy_page(device, cx.system()).to_owned();
    let service = cx.service::<ShellIntegrationV1>();
    cx.send(async move { service.open(Caller::default(), Open { target }).await });
}

fn config(env: &Env) -> Config {
    Config {
        mode: match env.setting::<String>("mode").as_str() {
            "flash" => Mode::Flash,
            "badge" => Mode::Badge,
            _ => Mode::Both,
        },
        off_alert: env.setting("offAlert"),
        badge_click: env.setting("badgeClick"),
        password_warn: env.setting("passwordWarn"),
        num_lock: env.setting("numLock"),
    }
}

impl Plugin for Indicators {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        view::widget(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.follow_settings(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.follow_settings(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::Widget {
            self.widget_visible = visible;
            self.follow_settings(cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Volume(volume) => self.volume(volume, cx),
            Act::Brightness(state) => self.brightness(state, cx),
            Act::Caps(state) => self.caps(state, cx),
            Act::Num(state) => self.num(state, cx),
            Act::InUse(in_use) => {
                self.holders = Holders { camera: in_use.camera, microphone: in_use.microphone };
                self.show_use(cx);
            }
            Act::SlideVolume => self.slide_volume(cx),
            Act::SlideBrightness => self.slide_brightness(cx),
            Act::PrivacyCamera => open_privacy(Device::Camera, cx),
            Act::PrivacyMicrophone => open_privacy(Device::Microphone, cx),
            Act::Focus(focused) => {
                self.in_password = focused.is_some_and(|field| field.password && !field.own);
                self.show_warning(cx);
            }
            Act::CapsOff => {
                let service = cx.service::<DeviceV1>();
                cx.send(async move { service.set_caps_lock(Caller::default(), SetLock { on: false }).await });
            }
        }
    }
}

impl Indicators {
    fn follow_settings(&mut self, cx: &mut Cx<Act>) {
        let popup: bool = cx.setting("levelPopup");
        let levels = popup || self.widget_visible;
        if follow(&mut self.volume_watch, levels, cx, |cx| cx.watch(AudioV1::volume(), (), Act::Volume)) {
            self.volume_seen = None;
        }
        if follow(&mut self.brightness_watch, levels, cx, |cx| cx.watch(ScreenV1::brightness(), (), Act::Brightness)) {
            self.brightness_seen = None;
        }
        if !popup {
            cx.hide_banner(LEVELS);
        }

        let hide = levels::hides_native_osd(popup && cx.setting::<bool>("hideNativeOsd"), cx.system() == "macos", false);
        if hide != self.osd_hidden {
            self.osd_hidden = hide;
            let service = cx.service::<ShellIntegrationV1>();
            cx.send(async move { service.hide_system_osd(Caller::default(), HideOsd { hidden: hide }).await });
        }

        let caps: bool = cx.setting("capsLock");
        if follow(&mut self.caps_watch, caps, cx, |cx| cx.watch(DeviceV1::caps_lock(), (), Act::Caps)) {
            self.caps_on = false;
            cx.hide_banner(CAPS_BANNER);
        }
        let num = caps && cx.setting("numLock") && cx.system() != "macos";
        follow(&mut self.num_watch, num, cx, |cx| cx.watch(DeviceV1::num_lock(), (), Act::Num));
        self.show_badge(cx);
        self.follow_focus(cx);

        let used: bool = cx.setting("deviceUseIndicator");
        if follow(&mut self.use_watch, used, cx, |cx| cx.watch(DeviceV1::in_use(), (), Act::InUse)) {
            self.holders = Holders::default();
        }
        self.show_use(cx);
    }

    fn volume(&mut self, volume: Volume, cx: &mut Cx<Act>) {
        if volume.unavailable {
            self.levels.volume = None;
            self.levels.muted = false;
            self.volume_seen = None;
            self.volume_hold = Hold::new(VOLUME_SETTLE_MS);
            return;
        }
        let reading = (percent(f64::from(volume.level) * 100.0), volume.muted);
        let news = self.volume_seen.is_some_and(|seen| seen != reading);
        self.volume_seen = Some(reading);
        let held = self.volume_hold.held(cx.now_ms());
        let change = Change::Volume { percent: reading.0, muted: reading.1 };
        self.levels = levels::apply(self.levels, change, held, false);
        if news && !held {
            self.pop(change, cx);
        }
    }

    fn brightness(&mut self, state: BrightnessState, cx: &mut Cx<Act>) {
        self.problem = state.problem.unwrap_or_default();
        let Some(now) = state.now else {
            self.levels.brightness = None;
            self.brightness_seen = None;
            self.brightness_settable = false;
            return;
        };
        self.brightness_settable = now.settable;
        let reading = percent(f64::from(now.level) * 100.0);
        let news = self.brightness_seen.is_some_and(|seen| seen != reading);
        self.brightness_seen = Some(reading);
        let held = self.brightness_hold.held(cx.now_ms());
        let change = Change::Brightness { percent: reading };
        self.levels = levels::apply(self.levels, change, false, held);
        if news && !held {
            self.pop(change, cx);
        }
    }

    fn pop(&mut self, change: Change, cx: &mut Cx<Act>) {
        if cx.setting("levelPopup") {
            let banner = view::level_banner(change, self.brightness_settable, cx);
            cx.banner(LEVELS, &banner);
        }
    }

    fn slide_volume(&mut self, cx: &mut Cx<Act>) {
        let Some(to) = cx.value::<f64>().map(percent) else {
            return;
        };
        let now = cx.now_ms();
        if !self.volume_hold.held(now) {
            self.drag_from = self.levels.volume.unwrap_or(to);
        }
        self.volume_hold.touch(now);
        self.levels.volume = Some(to);
        let request = SetVolume { level: f32::from(to) / 100.0, from: Some(f32::from(self.drag_from) / 100.0) };
        let service = cx.service::<AudioV1>();
        cx.send(async move { service.set_volume(Caller::default(), request).await });
        if cx.surface().is_some_and(|surface| surface.point == Point::Banner) {
            self.pop(Change::Volume { percent: to, muted: self.levels.muted }, cx);
        }
    }

    fn slide_brightness(&mut self, cx: &mut Cx<Act>) {
        let Some(to) = cx.value::<f64>().map(percent) else {
            return;
        };
        self.brightness_hold.touch(cx.now_ms());
        self.levels.brightness = Some(to);
        let request = SetBrightness { level: f32::from(to) / 100.0 };
        let service = cx.service::<ScreenV1>();
        cx.send(async move { service.set_brightness(Caller::default(), request).await });
        if cx.surface().is_some_and(|surface| surface.point == Point::Banner) {
            self.pop(Change::Brightness { percent: to }, cx);
        }
    }

    fn caps(&mut self, state: LockState, cx: &mut Cx<Act>) {
        self.caps_on = state.on;
        if state.cause == Some(Cause::Key) && caps::flashes(state.on, Source::Key, config(cx)) {
            let key = if state.on { "caps.on" } else { "caps.off" };
            let banner = view::lock_banner("arrow-big-up", cx.t(key), caps::alert_ms(state.on));
            cx.banner(CAPS_BANNER, &banner);
        }
        self.show_badge(cx);
        self.follow_focus(cx);
    }

    fn follow_focus(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.caps_watch.is_some() && self.caps_on && config(cx).password_warn && cx.system() != "macos";
        if follow(&mut self.focus_watch, wanted, cx, |cx| cx.watch(AccessibilityV1::focused(), (), Act::Focus)) {
            self.in_password = false;
        }
        self.show_warning(cx);
    }

    fn show_warning(&mut self, cx: &mut Cx<Act>) {
        if caps::warns_password(self.caps_on, self.in_password, config(cx), cx.system() == "macos") {
            let banner = view::password_banner(cx.t("caps.password"));
            cx.banner(CAPS_PASSWORD, &banner);
        } else {
            cx.hide_banner(CAPS_PASSWORD);
        }
    }

    fn num(&mut self, state: LockState, cx: &mut Cx<Act>) {
        if state.cause == Some(Cause::Key) && caps::flashes_num_lock(state.on, Source::Key, config(cx), cx.system() == "macos") {
            let key = if state.on { "num.on" } else { "num.off" };
            let banner = view::lock_banner("hash", cx.t(key), caps::alert_ms(state.on));
            cx.banner(CAPS_BANNER, &banner);
        }
    }

    fn show_badge(&mut self, cx: &mut Cx<Act>) {
        if self.caps_watch.is_some() && caps::shows_badge(self.caps_on, config(cx)) {
            let trail = Trail {
                icon: Some(IconSource::Name("arrow-big-up".to_owned())),
                name: cx.t("caps.on").to_owned(),
                level: Level::Ambient,
                on: if config(cx).badge_click { Action::of(&Act::CapsOff) } else { Action::default() },
                ..Trail::default()
            };
            cx.trail(CAPS_BADGE, &trail);
        } else {
            cx.hide_trail(CAPS_BADGE);
        }
    }

    fn show_use(&mut self, cx: &mut Cx<Act>) {
        let used = device::in_use(&self.holders);
        let Some(first) = used.first() else {
            cx.hide_trail(DEVICE_USE);
            return;
        };
        let names: Vec<String> = used.iter().map(|device| view::used_by(*device, &self.holders, cx)).collect();
        let trail = Trail {
            icon: Some(IconSource::Name(if *first == Device::Camera { "camera" } else { "mic" }.to_owned())),
            name: names.join(" · "),
            tone: if used.contains(&Device::Microphone) { Tone::Warn } else { Tone::Good },
            on: Action::of(if *first == Device::Camera { &Act::PrivacyCamera } else { &Act::PrivacyMicrophone }),
            ..Trail::default()
        };
        cx.trail(DEVICE_USE, &trail);
    }
}

fuyu_plugin::export!(Indicators);
