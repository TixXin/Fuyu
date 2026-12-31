mod attention;
mod banner;
mod desk;
mod form;
mod tide;
mod fuzz;
mod gate;
mod hold;
mod notices;
mod outlet;
mod slot;

use super::{
    attention::Cause,
    banner::{Banner, Button, Told},
    lane::Lane,
};

pub fn banner(plugin: &str, id: &str) -> Banner {
    Banner {
        plugin: plugin.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        ..Banner::default()
    }
}

pub fn question(plugin: &str, id: &str) -> Banner {
    Banner {
        lane: Lane::NeedsYou,
        cause: Cause::NeedsAnswer,
        buttons: vec![Button {
            action: "allow".to_owned(),
            label: "Allow".to_owned(),
            ..Button::default()
        }],
        ..banner(plugin, id)
    }
}

pub fn request(plugin: &str, id: &str) -> Banner {
    Banner {
        has_view: true,
        ..question(plugin, id)
    }
}

pub fn message(plugin: &str, id: &str) -> Banner {
    Banner {
        buttons: vec![Button {
            action: "open".to_owned(),
            label: "Open".to_owned(),
            ..Button::default()
        }],
        ..banner(plugin, id)
    }
}

pub fn alarm(plugin: &str, id: &str) -> Banner {
    Banner {
        cause: Cause::Timer,
        ..banner(plugin, id)
    }
}

pub fn said(told: &[Told]) -> Vec<String> {
    told.iter()
        .map(|told| match told {
            Told::Shown(banner) => format!("shown {}", banner.id),
            Told::Closed(banner, why) => format!("{why:?} {}", banner.id).to_lowercase(),
        })
        .collect()
}
