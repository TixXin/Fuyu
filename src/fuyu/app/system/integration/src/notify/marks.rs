use fuyu_system_integration::notify::Badge;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Label {
    Text(String),
    Bare,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub path: String,
    pub label: Label,
}

pub(super) fn same_path(one: &str, other: &str) -> bool {
    one.trim_end_matches('/') == other.trim_end_matches('/')
}

fn label_of<'a>(icons: &'a [Icon], path: &str) -> Option<&'a Label> {
    let own = icons.iter().filter(|icon| same_path(&icon.path, path));
    own.map(|icon| &icon.label).max_by_key(|label| match label {
        Label::Text(_) => 2,
        Label::Unreadable => 1,
        Label::Bare => 0,
    })
}

#[derive(Default)]
pub(super) struct Mark {
    badge: Option<Badge>,
    missed: bool,
}

impl Mark {
    pub fn badge(&self) -> Option<&Badge> {
        self.badge.as_ref()
    }

    pub fn see(&mut self, app: &str, path: Option<&str>, running: bool, icons: Option<&[Icon]>) {
        let label = icons.map(|icons| path.and_then(|path| label_of(icons, path)));
        if !running {
            let there = label.map_or(self.badge.is_some(), |label| label.is_some());
            self.settle(there.then(|| badge(app, false, "")));
            return;
        }
        match label.flatten() {
            Some(Label::Text(text)) => self.settle(Some(badge(app, true, text))),
            Some(Label::Bare) => {
                let had_text = self.badge.as_ref().is_some_and(|had| !had.text.is_empty());
                if had_text && !self.missed {
                    self.missed = true;
                } else {
                    self.settle(Some(badge(app, true, "")));
                }
            }
            Some(Label::Unreadable) | None => {}
        }
    }

    fn settle(&mut self, badge: Option<Badge>) {
        self.missed = false;
        self.badge = badge;
    }
}

fn badge(app: &str, running: bool, text: &str) -> Badge {
    Badge {
        app: app.to_owned(),
        running,
        text: text.to_owned(),
    }
}
