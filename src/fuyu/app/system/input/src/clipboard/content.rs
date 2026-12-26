use app_system_base::{Error, Result};
use fuyu_system_input::clipboard::{Kind, Program};

use super::{
    board::{Dialect, Items, Session},
    marks, payload, picture,
};

pub const WIN_TEXT: &str = "CF_UNICODETEXT";
pub const WIN_HTML: &str = "HTML Format";
pub const WIN_PNG: &str = "PNG";
pub const WIN_DIB: &str = "CF_DIB";
pub const WIN_DIBV5: &str = "CF_DIBV5";
pub const WIN_FILES: &str = "CF_HDROP";
pub const MAC_TEXT: &str = "public.utf8-plain-text";
pub const MAC_HTML: &str = "public.html";
pub const MAC_PNG: &str = "public.png";
pub const MAC_TIFF: &str = "public.tiff";
pub const MAC_FILE: &str = "public.file-url";
pub const MAC_REMOTE: &str = "com.apple.is-remote-clipboard";

const WIN_EMPTY: [&str; 2] = ["DataObject", "Ole Private Data"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    pub text: Option<String>,
    pub html: Option<String>,
    pub picture: Option<Picture>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub enum Want<'a> {
    Nothing,
    Listening,
    Only {
        kinds: &'a [Kind],
        include_private: bool,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub version: u64,
    pub names: Vec<String>,
    pub kinds: Vec<Kind>,
    pub private: bool,
    pub remote: bool,
    pub empty: bool,
    pub program: Option<Program>,
    pub held: Held,
}

pub fn see(session: &mut dyn Session, dialect: Dialect, want: Want<'_>) -> Option<Seen> {
    let version = session.version();
    let items = session.kinds();
    let private = marks::is_private(dialect, &items, |item, kind| session.data(item, kind));
    let mut names: Vec<String> = Vec::new();
    for name in items.iter().flatten() {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let empty = names.iter().all(|name| {
        dialect == Dialect::Windows && WIN_EMPTY.iter().any(|left| left.eq_ignore_ascii_case(name))
    });
    let held = match want {
        Want::Nothing => Held::default(),
        Want::Listening
        | Want::Only {
            include_private: false,
            ..
        } if private => Held::default(),
        Want::Listening => listened(session, dialect, &items),
        Want::Only { kinds, .. } => {
            let wants = |kind| kinds.is_empty() || kinds.contains(&kind);
            Held {
                text: wants(Kind::Text)
                    .then(|| text(session, dialect, &items))
                    .flatten(),
                html: wants(Kind::Html)
                    .then(|| html(session, dialect, &items))
                    .flatten(),
                picture: wants(Kind::Image)
                    .then(|| image_of(session, dialect, &items))
                    .flatten(),
                files: if wants(Kind::Files) {
                    files(session, dialect, &items)
                } else {
                    Vec::new()
                },
            }
        }
    };
    let remote = dialect == Dialect::Mac && names.iter().any(|name| name == MAC_REMOTE);
    let program = (!remote).then(|| session.program()).flatten();
    (session.version() == version).then(|| Seen {
        version,
        kinds: kinds_of(dialect, &names),
        names,
        private,
        remote,
        empty,
        program,
        held,
    })
}

fn listened(session: &mut dyn Session, dialect: Dialect, items: &[Vec<String>]) -> Held {
    let files = files(session, dialect, items);
    if !files.is_empty() {
        let picture = (files.len() == 1)
            .then(|| image_of(session, dialect, items))
            .flatten();
        return Held {
            picture,
            files,
            ..Held::default()
        };
    }
    let text = text(session, dialect, items);
    let is_blank = text.as_deref().is_none_or(|text| text.trim().is_empty());
    Held {
        html: html(session, dialect, items),
        picture: is_blank
            .then(|| image_of(session, dialect, items))
            .flatten(),
        text,
        files,
    }
}

pub fn kinds_of(dialect: Dialect, names: &[String]) -> Vec<Kind> {
    let has = |wanted: &[&str]| {
        names
            .iter()
            .any(|name| wanted.iter().any(|known| known.eq_ignore_ascii_case(name)))
    };
    let (text, html, image, files): (&[&str], &[&str], &[&str], &[&str]) = match dialect {
        Dialect::Windows => (
            &[WIN_TEXT, "CF_TEXT", "CF_OEMTEXT"],
            &[WIN_HTML],
            &[WIN_PNG, WIN_DIB, WIN_DIBV5, "CF_BITMAP"],
            &[WIN_FILES],
        ),
        Dialect::Mac => (&[MAC_TEXT], &[MAC_HTML], &[MAC_PNG, MAC_TIFF], &[MAC_FILE]),
    };
    [
        (Kind::Text, text),
        (Kind::Html, html),
        (Kind::Image, image),
        (Kind::Files, files),
    ]
    .into_iter()
    .filter_map(|(kind, wanted)| has(wanted).then_some(kind))
    .collect()
}

fn first(session: &mut dyn Session, items: &[Vec<String>], wanted: &str) -> Option<Vec<u8>> {
    items.iter().enumerate().find_map(|(item, kinds)| {
        let kind = kinds
            .iter()
            .find(|kind| kind.eq_ignore_ascii_case(wanted))?;
        session.data(item, kind)
    })
}

fn text(session: &mut dyn Session, dialect: Dialect, items: &[Vec<String>]) -> Option<String> {
    match dialect {
        Dialect::Windows => {
            first(session, items, WIN_TEXT).map(|bytes| payload::text_of_wide(&bytes))
        }
        Dialect::Mac => first(session, items, MAC_TEXT)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
    }
}

fn html(session: &mut dyn Session, dialect: Dialect, items: &[Vec<String>]) -> Option<String> {
    let html = match dialect {
        Dialect::Windows => {
            first(session, items, WIN_HTML).and_then(|bytes| payload::html_fragment(&bytes))
        }
        Dialect::Mac => first(session, items, MAC_HTML)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
    };
    html.filter(|html| !html.trim().is_empty())
}

fn image_of(session: &mut dyn Session, dialect: Dialect, items: &[Vec<String>]) -> Option<Picture> {
    match dialect {
        Dialect::Windows => first(session, items, WIN_PNG)
            .filter(|bytes| picture::is_png(bytes))
            .map(Picture::Png)
            .or_else(|| {
                first(session, items, WIN_DIBV5)
                    .or_else(|| first(session, items, WIN_DIB))
                    .map(Picture::Dib)
            }),
        Dialect::Mac => first(session, items, MAC_PNG)
            .filter(|bytes| picture::is_png(bytes))
            .or_else(|| {
                let item = items
                    .iter()
                    .position(|kinds| kinds.iter().any(|kind| kind == MAC_TIFF))?;
                session.converted_png(item)
            })
            .map(Picture::Png),
    }
}

fn files(session: &mut dyn Session, dialect: Dialect, items: &[Vec<String>]) -> Vec<String> {
    match dialect {
        Dialect::Windows => first(session, items, WIN_FILES)
            .map(|bytes| payload::dropped_files(&bytes))
            .unwrap_or_default(),
        Dialect::Mac => (0..items.len())
            .filter(|item| items[*item].iter().any(|kind| kind == MAC_FILE))
            .filter_map(|item| {
                let bytes = session.data(item, MAC_FILE)?;
                payload::path_of_file_url(&bytes)
            })
            .collect(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Outgoing {
    pub text: Option<String>,
    pub html: Option<String>,
    pub png: Option<Vec<u8>>,
    pub files: Vec<String>,
}

pub fn items_of(dialect: Dialect, outgoing: Outgoing, unrecorded: bool) -> Result<Items> {
    let Outgoing {
        text,
        html,
        png,
        files,
    } = outgoing;
    let mut first = Vec::new();
    let mut more = Items::new();
    let dib = match (dialect, &png) {
        (Dialect::Windows, Some(png)) => Some(
            picture::dib_of_png(png)
                .ok_or_else(|| Error::invalid("the picture cannot be decoded"))?,
        ),
        _ => None,
    };
    let mut put = |kind: &str, bytes: Vec<u8>| first.push((kind.to_owned(), bytes));
    match dialect {
        Dialect::Windows => {
            if let Some(text) = text {
                put(WIN_TEXT, payload::wide_text(&text));
            }
            if let Some(html) = html {
                put(WIN_HTML, payload::cf_html(&html));
            }
            if let Some(png) = png {
                put(WIN_PNG, png);
            }
            if let Some(dib) = dib {
                put(WIN_DIBV5, dib);
            }
            if !files.is_empty() {
                put(WIN_FILES, payload::drop_files(&files));
            }
        }
        Dialect::Mac => {
            if let Some(text) = text {
                put(MAC_TEXT, text.into_bytes());
            }
            if let Some(html) = html {
                put(MAC_HTML, html.into_bytes());
            }
            if let Some(png) = png {
                put(MAC_PNG, png);
            }
            for (number, path) in files.iter().enumerate() {
                let url = payload::file_url(path).into_bytes();
                if number == 0 {
                    put(MAC_FILE, url);
                } else {
                    more.push(vec![(MAC_FILE.to_owned(), url)]);
                }
            }
        }
    }
    if unrecorded {
        first.extend(marks::unrecorded(dialect));
    }
    let mut items = vec![first];
    items.extend(more);
    Ok(items)
}
