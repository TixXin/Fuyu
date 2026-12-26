use fuyu_plugin::view::{Amount, Banner, IconSource, Level, Size, Tone, column, icon, progress, row, slider, text};
use fuyu_plugin::{Env, Node};

use crate::model::device::{Device, Holders};
use crate::model::levels::{self, Change, Icon, POPUP_MS};
use crate::{Act, Indicators};

fn name_of(change: Change) -> &'static str {
    match levels::icon(change) {
        Icon::Muted => "volume-x",
        Icon::Quiet => "volume-1",
        Icon::Loud => "volume-2",
        Icon::Brightness => "sun",
    }
}

fn bar(change: Change, settable: bool, env: &Env) -> Node {
    let (name, value, act) = match change {
        Change::Volume { percent, .. } => (env.t("level.volume_name"), percent, Act::SlideVolume),
        Change::Brightness { percent } => (env.t("level.brightness_name"), percent, Act::SlideBrightness),
    };
    if matches!(change, Change::Brightness { .. }) && !settable {
        return progress(name, Amount::Value(f64::from(value) / 100.0)).into();
    }
    slider(name, 0.0, 100.0, f64::from(value)).live().on(act).into()
}

pub fn level_banner(change: Change, settable: bool, env: &Env) -> Banner {
    let title = match change {
        Change::Volume { muted: true, .. } => env.t("level.muted").to_owned(),
        Change::Volume { percent, .. } => env.tf("level.volume", &[("percent", &percent)]),
        Change::Brightness { percent } => env.tf("level.brightness", &[("percent", &percent)]),
    };
    Banner {
        title,
        icon: Some(IconSource::Name(name_of(change).to_owned())),
        content: Some(Box::new(bar(change, settable, env))),
        ttl_ms: POPUP_MS,
        ..Banner::default()
    }
}

pub fn lock_banner(symbol: &str, title: &str, ttl_ms: u64) -> Banner {
    Banner { title: title.to_owned(), icon: Some(IconSource::Name(symbol.to_owned())), ttl_ms, ..Banner::default() }
}

pub fn password_banner(title: &str) -> Banner {
    Banner {
        title: title.to_owned(),
        icon: Some(IconSource::Name("arrow-big-up".to_owned())),
        tone: Tone::Warn,
        level: Level::Urgent,
        ..Banner::default()
    }
}

pub fn used_by(device: Device, holders: &Holders, env: &Env) -> String {
    let (apps, named, unnamed) = match device {
        Device::Camera => (&holders.camera, "device.camera", "device.camera_unnamed"),
        Device::Microphone => (&holders.microphone, "device.microphone", "device.microphone_unnamed"),
    };
    let known: Vec<&str> = apps.iter().map(String::as_str).filter(|app| !app.is_empty()).collect();
    if known.is_empty() { env.t(unnamed).to_owned() } else { env.tf(named, &[("apps", &known.join(", "))]) }
}

pub fn widget(indicators: &Indicators, env: &Env) -> Node {
    let shown = indicators.levels;
    let line = |symbol: &str, control: Node| row([Node::from(icon(symbol)), control]).gap(Size::S);
    let missing = |why: &str| Node::from(text(why).tone(Tone::Dim));
    let volume = match shown.volume {
        Some(percent) => {
            let change = Change::Volume { percent, muted: shown.muted };
            line(name_of(change), bar(change, true, env))
        }
        None => line("volume-2", missing(env.t("level.unknown"))),
    };
    let brightness = match shown.brightness {
        Some(percent) => line("sun", bar(Change::Brightness { percent }, indicators.brightness_settable, env)),
        None if indicators.problem.is_empty() => line("sun", missing(env.t("level.unknown"))),
        None if env.system() == "macos" => line("sun", missing(env.t("level.built_in_only"))),
        None => line("sun", missing(env.t("level.no_brightness"))),
    };
    column([volume, brightness]).gap(Size::M).into()
}
