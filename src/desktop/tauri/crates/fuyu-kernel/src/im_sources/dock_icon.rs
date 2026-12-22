use super::state::BadgeReading;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconLabel {
    Read(Option<String>),
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockEntry {
    pub path: String,
    pub label: IconLabel,
}

pub fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

fn find_label(dock: &[DockEntry], app_paths: &[String]) -> Option<Option<String>> {
    let icons: Vec<&DockEntry> =
        dock.iter().filter(|entry| app_paths.iter().any(|path| same_path(&entry.path, path))).collect();
    let badge = icons.iter().find_map(|icon| match &icon.label {
        IconLabel::Read(Some(label)) => Some(label.clone()),
        _ => None,
    });
    if badge.is_some() {
        return Some(badge);
    }
    let all_read = icons.iter().all(|icon| icon.label != IconLabel::Unreadable);
    (!icons.is_empty() && all_read).then_some(None)
}

#[derive(Debug, Default)]
pub struct IconWatch {
    last: Option<BadgeReading>,
    emptied: bool,
}

impl IconWatch {
    pub fn not_allowed(&mut self) -> Option<BadgeReading> {
        self.settle(BadgeReading::NotAllowed)
    }

    pub fn look(&mut self, running: bool, dock: Option<&[DockEntry]>, app_paths: &[String]) -> Option<BadgeReading> {
        if !running {
            return self.settle(BadgeReading::NotInDock);
        }
        let Some(label) = dock.and_then(|dock| find_label(dock, app_paths)) else {
            return if self.last.is_none() { self.settle(BadgeReading::NotInDock) } else { None };
        };
        let had_badge = matches!(self.last, Some(BadgeReading::Label(Some(_))));
        if label.is_none() && had_badge && !self.emptied {
            self.emptied = true;
            return None;
        }
        self.settle(BadgeReading::Label(label))
    }

    fn settle(&mut self, reading: BadgeReading) -> Option<BadgeReading> {
        self.emptied = false;
        if self.last.as_ref() == Some(&reading) {
            return None;
        }
        self.last = Some(reading.clone());
        Some(reading)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "/Applications/WeChat.app";

    fn dock(label: IconLabel) -> Vec<DockEntry> {
        vec![
            DockEntry { path: "/Applications/Other.app/".into(), label: IconLabel::Read(Some("9".into())) },
            DockEntry { path: format!("{APP}/"), label },
        ]
    }

    fn badge(label: &str) -> IconLabel {
        IconLabel::Read(Some(label.into()))
    }

    fn look(watch: &mut IconWatch, running: bool, dock: Option<Vec<DockEntry>>) -> Option<BadgeReading> {
        watch.look(running, dock.as_deref(), &[APP.to_string()])
    }

    fn with_badge() -> IconWatch {
        let mut watch = IconWatch::default();
        assert_eq!(look(&mut watch, true, Some(dock(badge("5")))), Some(BadgeReading::Label(Some("5".into()))));
        watch
    }

    #[test]
    fn a_dock_that_cannot_be_read_changes_nothing() {
        let mut watch = with_badge();
        assert_eq!(look(&mut watch, true, None), None);
        assert_eq!(look(&mut watch, true, Some(Vec::new())), None);
        assert_eq!(look(&mut watch, true, Some(dock(IconLabel::Unreadable))), None);
        assert_eq!(look(&mut watch, true, Some(dock(badge("5")))), None);
        assert_eq!(look(&mut watch, true, Some(dock(badge("6")))), Some(BadgeReading::Label(Some("6".into()))));
    }

    #[test]
    fn a_badge_is_gone_only_when_it_is_missing_twice() {
        let mut watch = with_badge();
        assert_eq!(look(&mut watch, true, Some(dock(IconLabel::Read(None)))), None);
        assert_eq!(look(&mut watch, true, Some(dock(badge("5")))), None);
        assert_eq!(look(&mut watch, true, Some(dock(IconLabel::Read(None)))), None);
        assert_eq!(look(&mut watch, true, Some(dock(IconLabel::Read(None)))), Some(BadgeReading::Label(None)));
        assert_eq!(look(&mut watch, true, Some(dock(IconLabel::Read(None)))), None);
    }

    #[test]
    fn an_app_that_quit_is_out_of_sight_even_when_its_icon_stays() {
        let mut watch = with_badge();
        assert_eq!(look(&mut watch, false, Some(dock(IconLabel::Read(None)))), Some(BadgeReading::NotInDock));
        assert_eq!(look(&mut watch, false, None), None);
        assert_eq!(look(&mut watch, true, Some(dock(IconLabel::Read(None)))), Some(BadgeReading::Label(None)));
    }

    #[test]
    fn the_first_look_always_says_something() {
        assert_eq!(look(&mut IconWatch::default(), true, None), Some(BadgeReading::NotInDock));
        let mut watch = IconWatch::default();
        assert_eq!(watch.not_allowed(), Some(BadgeReading::NotAllowed));
        assert_eq!(watch.not_allowed(), None);
        assert_eq!(look(&mut watch, true, Some(dock(badge("2")))), Some(BadgeReading::Label(Some("2".into()))));
    }

    #[test]
    fn a_badge_on_any_of_the_app_s_icons_counts() {
        let paths = ["/Applications/Telegram.app".to_string(), "/Applications/Telegram Desktop.app".to_string()];
        let entries = [
            DockEntry { path: format!("{}/", paths[0]), label: IconLabel::Read(None) },
            DockEntry { path: paths[1].clone(), label: badge("4") },
        ];
        assert_eq!(IconWatch::default().look(true, Some(&entries), &paths), Some(BadgeReading::Label(Some("4".into()))));
    }
}
