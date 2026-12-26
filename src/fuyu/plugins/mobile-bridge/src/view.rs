use fuyu_plugin::view::{
    Align, Clock, Control, Field, List, Section, Size, Tone, button, column, empty, form, image, row, row_item, text, time_text,
};
use fuyu_plugin::{Env, Node};

use crate::asking::buttons;
use crate::book::Device;
use crate::state::{LinkKind, RelayState, Trouble};
use crate::wire::{fingerprint, unb64};
use crate::{Act, MobileBridge};

const PICTURE_WIDTH: u32 = 224;
const CLOCK_REFUSED: &str = "ROOM_PROOF_CLOCK";

pub fn page(bridge: &MobileBridge, env: &Env) -> Node {
    if !bridge.config.enabled {
        let off = empty(env.t("page.offTitle")).hint(env.t("page.offHint")).icon("smartphone").into();
        return if bridge.book.devices.is_empty() { off } else { column([off, devices(bridge, env)]).gap(Size::L).into() };
    }
    let mut parts: Vec<Node> = vec![text(env.t("page.hint")).dim().into()];
    parts.push(state(bridge, env));
    parts.extend(asking(bridge, env));
    parts.push(pairing(bridge, env));
    parts.push(devices(bridge, env));
    parts.push(connection(bridge, env));
    column(parts).gap(Size::L).into()
}

fn trouble_key(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::PortInUse => "trouble.portInUse",
        Trouble::ListenFailed => "trouble.listenFailed",
        Trouble::Keys => "trouble.keys",
        Trouble::KeysRefused => "trouble.keysRefused",
        Trouble::KeysDamaged => "trouble.keysDamaged",
        Trouble::BookUnreadable => "trouble.bookUnreadable",
        Trouble::BookDamaged => "trouble.bookDamaged",
    }
}

fn state(bridge: &MobileBridge, env: &Env) -> Node {
    let config = &bridge.config;
    if let Some(trouble) = bridge.run.trouble.or(bridge.run.port_trouble) {
        let said = text(env.t(trouble_key(trouble))).tone(Tone::Danger);
        if trouble != Trouble::KeysRefused {
            return said.into();
        }
        let again = button(env.t("page.tryAgain")).busy(bridge.run.importing || bridge.run.loading).on(Act::Retry);
        return column([Node::from(said), row([Node::from(again)]).into()]).into();
    }
    if !config.lan && config.relay.is_none() {
        return text(env.t("trouble.noAddress")).tone(Tone::Warn).into();
    }
    if !bridge.is_running() {
        let asks = env.system() == "macos" && (bridge.run.importing || bridge.run.loading);
        return text(env.t(if asks { "page.startingAsks" } else { "page.starting" })).dim().into();
    }
    let said = match bridge.live.listen {
        Some(listen) if listen.port != listen.wanted => env.tf("page.movedPort", &[("port", &listen.port), ("wanted", &listen.wanted)]),
        Some(listen) => env.tf("page.runningPort", &[("port", &listen.port)]),
        None if config.lan => env.t("page.noPort").to_owned(),
        None => env.t("page.runningRelay").to_owned(),
    };
    text(said).tone(Tone::Good).into()
}

fn asking(bridge: &MobileBridge, env: &Env) -> Option<Node> {
    let asking = bridge.run.asking.as_ref().filter(|asking| !asking.approved)?;
    let code = asking.code.as_ref()?;
    let [allow, deny] = buttons(asking.no, env);
    let name = asking.hello.label();
    let said: [Node; 3] = [
        text(env.tf("pair.askTitle", &[("name", &name)])).bold().into(),
        text(env.tf("pair.askBody", &[("code", code)])).into(),
        row([Node::from(allow), deny.into()]).wrap().into(),
    ];
    Some(column(said).card().into())
}

fn pairing(bridge: &MobileBridge, env: &Env) -> Node {
    let mut parts: Vec<Node> = vec![text(env.t("page.pairHint")).dim().into()];
    let now = env.now_ms();
    if let Some(shown) = bridge.run.shown.as_ref().filter(|shown| shown.until > now) {
        if let Some(id) = shown.picture {
            parts.push(image(format!("blob:{id}"), env.t("page.qrName")).ratio(1.0).width(PICTURE_WIDTH).contain().into());
        }
        let left: [Node; 2] = [text(env.t("page.expires")).dim().into(), time_text(Clock::Countdown(shown.until)).into()];
        parts.push(row(left).align(Align::Center).into());
        let copy = env.t(if shown.copied { "page.copied" } else { "page.copy" });
        parts.push(row([Node::from(button(copy).on(Act::CopyCode)), button(env.t("page.discard")).on(Act::CancelPair).into()]).wrap().into());
    } else {
        let ready = bridge.is_running();
        let start = button(env.t("page.pairStart")).primary().busy(bridge.run.pairing.is_some()).disabled(!ready).on(Act::Pair);
        parts.push(row([Node::from(start)]).into());
        if bridge.run.no_address {
            parts.push(text(env.t("page.noAddresses")).tone(Tone::Warn).into());
        }
    }
    if let Some(public) = bridge.live.identity.as_ref().and_then(|identity| unb64(&identity.public)) {
        let print = fingerprint(&public);
        parts.push(text(env.tf("page.fingerprint", &[("print", &print)])).dim().size(Size::S).into());
    }
    column(parts).title(env.t("page.pairTitle")).into()
}

fn tag(id: &str) -> String {
    let plain: Vec<char> = id.chars().filter(char::is_ascii_alphanumeric).collect();
    plain[plain.len().saturating_sub(6)..].iter().collect::<String>().to_ascii_uppercase()
}

fn devices(bridge: &MobileBridge, env: &Env) -> Node {
    let title = env.t("page.devicesTitle");
    if bridge.book.devices.is_empty() {
        return column([Node::from(text(env.t("page.devicesEmpty")).dim())]).title(title).into();
    }
    let rows = bridge.book.devices.iter().map(|device| {
        let live = bridge.live.talks.iter().find(|talk| talk.verified && talk.device == device.id).map(|talk| talk.kind);
        let link = match live {
            Some(LinkKind::Lan) => "link.lan",
            Some(LinkKind::Tailscale) => "link.tailscale",
            Some(LinkKind::Relay) => "link.relay",
            None => "link.offline",
        };
        let mut meta: Vec<Node> = former(device, env).into_iter().map(|said| text(said).dim().size(Size::S).into()).collect();
        let seen: [Node; 2] = [
            text(env.t("page.lastSeen")).dim().size(Size::S).into(),
            time_text(Clock::Ago(device.last_seen_at)).tone(Tone::Dim).size(Size::S).into(),
        ];
        meta.push(row(seen).into());
        row_item(device.id.clone(), format!("{} #{}", device.name, tag(&device.id)))
            .meta(column(meta))
            .trail(text(env.t(link)).size(Size::S).tone(if live.is_some() { Tone::Good } else { Tone::Dim }))
            .button(button(env.t("page.revoke")).danger().confirm(env.t("page.revokeSure")).on(Act::Revoke(device.id.clone())))
    });
    column([Node::from(List::of("devices", rows))]).title(title).into()
}

fn former(device: &Device, env: &Env) -> Option<String> {
    let former = device.former()?;
    let previous = device.previous_name.as_deref().filter(|name| *name != device.name && *name != former);
    Some(match previous {
        Some(previous) => env.tf("page.renamedTwice", &[("former", &former), ("previous", &previous)]),
        None => env.tf("page.renamed", &[("former", &former)]),
    })
}

fn status(key: &str, title: &str, said: String, tone: Tone) -> Field {
    Field::new(key, title, Control::Status { text: said, tone })
}

fn connection(bridge: &MobileBridge, env: &Env) -> Node {
    let config = &bridge.config;
    let mut rows = vec![status("name", env.t("page.name"), config.name.clone(), Tone::Plain)];
    if bridge.live.listen.is_some() && bridge.is_running() {
        let found = bridge.endpoints();
        let all: Vec<&str> = found.lan.iter().chain(&found.tailscale).map(String::as_str).collect();
        let (said, tone) = if all.is_empty() { (env.t("page.noLan").to_owned(), Tone::Dim) } else { (all.join(" · "), Tone::Plain) };
        rows.push(status("addresses", env.t("page.addresses"), said, tone));
    }
    if config.discoverable && config.lan {
        rows.push(status("risk", env.t("page.discoverable"), env.t("page.discoverableRisk").to_owned(), Tone::Warn));
    }
    if config.relay_wanted {
        let clock = bridge.run.relay_error == CLOCK_REFUSED && bridge.run.relay != RelayState::Online;
        let (key, tone) = match bridge.run.relay {
            _ if config.relay.is_none() => ("relay.noAddress", Tone::Warn),
            _ if clock => ("relay.clock", Tone::Danger),
            RelayState::Connecting => ("relay.connecting", Tone::Dim),
            RelayState::Online => ("relay.online", Tone::Good),
            RelayState::Offline => ("relay.offline", Tone::Warn),
            RelayState::Refused => ("relay.refused", Tone::Danger),
        };
        rows.push(status("relay", env.t("page.relay"), env.t(key).to_owned(), tone));
        if bridge.run.room_lost {
            rows.push(status("room", env.t("page.room"), env.t("page.roomLost").to_owned(), Tone::Warn));
        }
        let kept = bridge.run.access_code.is_some();
        let placeholder = env.t(if kept { "page.accessKept" } else { "page.accessNone" }).to_owned();
        rows.push(Field::new("access", env.t("page.access"), Control::Secret { kept, placeholder }));
        if kept {
            rows.push(Field::new("clearAccess", env.t("page.accessClear"), Control::Button { label: env.t("page.clear").to_owned() }));
        }
        if bridge.run.access_unread {
            rows.push(status("accessUnread", env.t("page.access"), env.t("page.accessUnread").to_owned(), Tone::Warn));
        }
        if bridge.run.access_code_lost {
            rows.push(status("accessLost", env.t("page.access"), env.t("page.accessLost").to_owned(), Tone::Danger));
        }
    }
    let hint = env.t("page.linkHint").to_owned();
    form([Section { title: env.t("page.linkTitle").to_owned(), hint, rows }]).on(Act::Form).into()
}
