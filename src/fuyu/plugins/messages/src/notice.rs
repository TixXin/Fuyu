use fuyu_plugin::Env;
use fuyu_plugin::view::{Banner, IconSource, Tone, Trail, button};

use crate::Act;
use crate::book::{Item, Kind, Unread};
use crate::feed::count_text;
use crate::words::{cut, one_line};

const TITLE: usize = 120;
const BODY: usize = 300;
const PICKED_MS: u64 = 6_000;

pub struct Up {
    pub source: String,
    pub id: String,
    pub more: u32,
}

pub fn title(item: &Item, env: &Env) -> String {
    match item.kind {
        Kind::Words => item.title.clone(),
        Kind::Hint => env.t("item.hint").to_owned(),
        Kind::Count(count) => env.tf("item.count", &[("n", &count)]),
    }
}

fn symbol() -> Option<IconSource> {
    Some(IconSource::Name("message-circle".to_owned()))
}

pub fn banner(item: &Item, name: &str, more: u32, env: &Env) -> Banner {
    let title = title(item, env);
    let title = if title == name {
        title
    } else {
        env.tf("banner.title", &[("source", &name), ("title", &title)])
    };
    let mut body = one_line(&item.body);
    if more > 0 {
        let more = env.tf("banner.more", &[("n", &more)]);
        body = if body.is_empty() {
            more
        } else {
            env.tf(
                "banner.with-more",
                &[("body", &cut(&body, 90)), ("more", &more)],
            )
        };
    }
    let at = (item.source.clone(), item.id.clone());
    let open = button(env.t("action.open")).on(Act::Open(at.0.clone(), at.1.clone()));
    let later = button(env.t("action.later")).on(Act::Later(at.0.clone(), at.1.clone()));
    let code = item.code.as_ref().filter(|_| env.setting("otpCopy"));
    let copy = code.map(|code| {
        button(env.tf("action.copy-code", &[("code", code)]))
            .primary()
            .on(Act::CopyCode(at.0.clone(), at.1.clone()))
    });
    Banner::new()
        .with_title(cut(&title, TITLE))
        .with_body(cut(&body, BODY))
        .with_icon(symbol())
        .with_tone(Tone::Accent)
        .with_buttons(copy.into_iter().chain([open, later]).collect())
        .with_on(fuyu_plugin::view::Action::of(&Act::Open(at.0, at.1)))
        .with_ttl_ms(if item.source.starts_with("app:") {
            PICKED_MS
        } else {
            0
        })
}

pub fn locked(name: &str, count: u32, env: &Env) -> Banner {
    let body = env.tf(
        if count == 1 {
            "banner.locked-one"
        } else {
            "banner.locked"
        },
        &[("n", &count)],
    );
    Banner::new().with_title(name.to_owned()).with_body(body).with_icon(symbol()).with_tone(Tone::Accent)
}

pub fn said(words: &str) -> Banner {
    Banner::new().with_title(words.to_owned()).with_icon(symbol())
}

pub fn trail(unread: Unread, env: &Env) -> Trail {
    let text = if unread.count > 0 {
        count_text(unread)
    } else {
        env.t("bar.new").to_owned()
    };
    let name = if unread.count > 0 {
        env.tf("bar.unread", &[("n", &unread.count)])
    } else {
        env.t("item.hint").to_owned()
    };
    Trail::new().with_icon(symbol()).with_text(text).with_tone(Tone::Accent).with_name(name)
}
