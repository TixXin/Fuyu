use fuyu_plugin::view::{Control, Field, Section, Tone, column, empty, form, text};
use fuyu_plugin::{Env, Node, Point, Surface};

use crate::bark::{BarkError, push_url};
use crate::config::{Channel, PushConfig};
use crate::{Act, Push, StatusNote};

const NARROW_WIDTH: u32 = 360;

pub fn error_text(error: &BarkError, env: &Env) -> String {
    match error {
        BarkError::NoKey => env.t("error.noKey").to_owned(),
        BarkError::Key => env.t("error.key").to_owned(),
        BarkError::Server => env.t("error.server").to_owned(),
        BarkError::Scheme => env.t("error.scheme").to_owned(),
        BarkError::Unreachable => env.t("error.unreachable").to_owned(),
        BarkError::UnknownKey => env.t("error.unknownKey").to_owned(),
        BarkError::Status(status) => env.tf("error.status", &[("status", status)]),
        BarkError::KeyStore => env.t("error.keyStore").to_owned(),
    }
}

pub fn note_text(note: &StatusNote, env: &Env) -> (String, Tone) {
    match note {
        StatusNote::KeySaved => (env.t("page.keySaved").to_owned(), Tone::Good),
        StatusNote::KeyCleared => (env.t("page.keyCleared").to_owned(), Tone::Plain),
        StatusNote::TestSent => (env.t("page.testSent").to_owned(), Tone::Good),
        StatusNote::ChatUnavailable => (env.t("error.chatUnavailable").to_owned(), Tone::Warn),
        StatusNote::Error(error) => (error_text(error, env), Tone::Danger),
    }
}

pub fn surface(plugin: &Push, surface: &Surface, env: &Env) -> Node {
    let config = plugin.config(env);
    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;
    match surface.point {
        Point::Onboarding => onboarding(plugin, &config, env, narrow),
        _ => settings_page(plugin, &config, env, narrow),
    }
}

fn settings_page(plugin: &Push, config: &PushConfig, env: &Env, narrow: bool) -> Node {
    if !config.enabled {
        return empty(env.t("page.offTitle"))
            .hint(env.t("page.offHint"))
            .icon("smartphone")
            .into();
    }
    let sections = match config.channel {
        Channel::Bark => vec![bark_section(plugin, config, env, narrow), delivery_section(plugin, config, env, narrow)],
        Channel::CcConnect => vec![chat_section(config, env, narrow), delivery_section(plugin, config, env, narrow)],
    };
    let note = match config.channel {
        Channel::Bark => env.t("page.privacyBark"),
        Channel::CcConnect => env.t("page.privacyChat"),
    };
    column([Node::from(form(sections).on(Act::Form)), text(note).dim().into()]).into()
}

fn onboarding(plugin: &Push, config: &PushConfig, env: &Env, narrow: bool) -> Node {
    let hint = env.t(if narrow { "onboarding.narrowHint" } else { "onboarding.hint" });
    let (switch_text, switch_tone) = if config.enabled {
        (env.t("onboarding.switchOn").to_owned(), Tone::Good)
    } else {
        (env.t("onboarding.switchOff").to_owned(), Tone::Dim)
    };
    let mut rows = vec![Field::new(
        "switch",
        env.t("onboarding.switchLabel"),
        Control::Status { text: switch_text, tone: switch_tone },
    )];
    rows.extend(key_fields(plugin, env, narrow));
    rows.push(test_field(plugin, config, env, true));
    if let Some(note) = &plugin.status {
        let (msg, tone) = note_text(note, env);
        rows.push(Field::new("result", env.t("page.resultLabel"), Control::Status { text: msg, tone }));
    }
    let section = Section { title: env.t("onboarding.title").to_owned(), hint: hint.to_owned(), rows };
    column([Node::from(form([section]).on(Act::Form)), text(env.t("onboarding.note")).dim().into()]).into()
}

fn bark_section(plugin: &Push, config: &PushConfig, env: &Env, narrow: bool) -> Section {
    let mut rows = Vec::new();
    let (server_text, server_tone) = match push_url(&config.server) {
        Ok(_) if config.server.is_empty() => (env.t("page.serverDefault").to_owned(), Tone::Dim),
        Ok(_) => (config.server.clone(), Tone::Plain),
        Err(error) => (error_text(&error, env), Tone::Danger),
    };
    rows.push(Field::new("server", env.t("page.serverLabel"), Control::Status { text: server_text, tone: server_tone }));
    rows.extend(key_fields(plugin, env, narrow));
    let hint = if narrow { "" } else { env.t("page.barkHint") };
    Section { title: env.t("page.barkTitle").to_owned(), hint: hint.to_owned(), rows }
}

fn key_fields(plugin: &Push, env: &Env, narrow: bool) -> Vec<Field> {
    let kept = plugin.has_bark_key;
    let placeholder = env.t(if kept { "page.keySavedPlaceholder" } else { "page.keyPlaceholder" });
    let mut key_row = Field::new("key", env.t("page.keyLabel"), Control::Secret { kept, placeholder: placeholder.to_owned() });
    if !narrow {
        key_row.help = env.t("page.keyHint").to_owned();
    }
    let status_text = if kept {
        env.t(if env.system() == "macos" { "page.keySavedMac" } else { "page.keySavedWin" })
    } else {
        env.t("page.keyMissing")
    };
    let status_tone = if kept { Tone::Good } else { Tone::Dim };
    let mut rows = vec![
        key_row,
        Field::new("keyStatus", env.t("page.keyStatusLabel"), Control::Status { text: status_text.to_owned(), tone: status_tone }),
    ];
    if kept {
        let mut clear = Field::new("clear", env.t("page.keyClearTitle"), Control::Button { label: env.t("page.keyClear").to_owned() });
        if plugin.busy {
            clear.disabled = env.t("page.testDisabledBusy").to_owned();
        }
        rows.push(clear);
    }
    rows
}

fn chat_section(config: &PushConfig, env: &Env, narrow: bool) -> Section {
    let mut rows = vec![Field::new(
        "chatUnavailable",
        env.t("page.chatUnavailableTitle"),
        Control::Status { text: env.t("page.chatUnavailable").to_owned(), tone: Tone::Warn },
    )];
    let title_only = env.t(if config.title_only { "page.chatTitleOnlyOn" } else { "page.chatTitleOnlyOff" });
    rows.push(Field::new("titleOnly", env.t("page.chatTitleOnlyLabel"), Control::Status { text: title_only.to_owned(), tone: Tone::Dim }));
    let host_count = config.cc_connect.len();
    let chat_count: usize = config.cc_connect.values().map(|host| host.chats.len()).sum();
    let routes_text = if chat_count == 0 {
        env.t("page.chatRoutesEmpty").to_owned()
    } else {
        env.tf("page.chatRoutesCount", &[("hosts", &host_count), ("chats", &chat_count)])
    };
    rows.push(Field::new("routes", env.t("page.chatRoutesLabel"), Control::Status { text: routes_text, tone: Tone::Dim }));
    let hint = if narrow { "" } else { env.t("page.chatHint") };
    Section { title: env.t("page.chatTitle").to_owned(), hint: hint.to_owned(), rows }
}

fn delivery_section(plugin: &Push, config: &PushConfig, env: &Env, narrow: bool) -> Section {
    let away = if config.away_minutes == 0 {
        env.t("page.awayAlways").to_owned()
    } else {
        env.tf("page.awayLockOnly", &[("minutes", &config.away_minutes)])
    };
    let queued = plugin.queue.len();
    let queue_text = if queued == 0 {
        env.t("page.queueEmpty").to_owned()
    } else {
        env.tf("page.queueCount", &[("count", &queued)])
    };
    let mut rows = vec![
        Field::new("away", env.t("page.awayLabel"), Control::Status { text: away, tone: Tone::Plain }),
        Field::new("queue", env.t("page.queueLabel"), Control::Status { text: queue_text, tone: Tone::Dim }),
    ];
    if !narrow || !config.muted_hosts.is_empty() {
        let muted = if config.muted_hosts.is_empty() {
            env.t("page.mutedNone").to_owned()
        } else {
            config.muted_hosts.join(", ")
        };
        rows.push(Field::new("muted", env.t("page.mutedLabel"), Control::Status { text: muted, tone: Tone::Dim }));
    }
    rows.push(test_field(plugin, config, env, false));
    if let Some(note) = &plugin.status {
        let (msg, tone) = note_text(note, env);
        rows.push(Field::new("result", env.t("page.resultLabel"), Control::Status { text: msg, tone }));
    }
    Section { title: env.t("page.deliveryTitle").to_owned(), hint: String::new(), rows }
}

fn test_field(plugin: &Push, config: &PushConfig, env: &Env, force_bark: bool) -> Field {
    let label = env.t(if plugin.busy { "page.testSending" } else { "page.testAction" });
    let mut field = Field::new("test", env.t("page.testTitle"), Control::Button { label: label.to_owned() });
    if plugin.busy {
        field.disabled = env.t("page.testDisabledBusy").to_owned();
    } else if !force_bark && config.channel == Channel::CcConnect {
        field.disabled = env.t("page.testDisabledChat").to_owned();
    } else if !plugin.has_bark_key {
        field.disabled = env.t("page.testDisabledNoKey").to_owned();
    }
    field
}
