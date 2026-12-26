const TABLE: [(&str, &str, &str); 27] = [
    ("actions", "@fuyu/actions", "picked"),
    ("clipboard-recent", "@fuyu/clipboard-history", "recent"),
    ("launcher", "@fuyu/launcher", "quick"),
    ("lyrics", "@fuyu/lyrics", "lines"),
    ("music", "@fuyu/music", "now"),
    ("shelf", "@fuyu/file-shelf", "shelf"),
    ("translate", "@fuyu/translation", "translate"),
    ("unread", "@fuyu/messages", "unread"),
    ("levels", "@fuyu/system-indicators", "levels"),
    ("today", "@fuyu/daily-widgets", "today"),
    ("streak", "@fuyu/daily-widgets", "streak"),
    ("habits", "@fuyu/daily-widgets", "habits"),
    ("water", "@fuyu/daily-widgets", "water"),
    ("note", "@fuyu/daily-widgets", "note"),
    ("sun", "@fuyu/daily-widgets", "sun"),
    ("year-progress", "@fuyu/daily-widgets", "year-progress"),
    ("countdown", "@fuyu/countdown", "card"),
    ("world-clock", "@fuyu/world-clock", "world-clock"),
    ("todos", "@fuyu/todos", "today"),
    ("weather", "@fuyu/weather", "card"),
    ("world-clock-desktop", "@fuyu/world-clock", "world-clock"),
    ("system-status", "@fuyu/system-monitor", "system-status"),
    ("network", "@fuyu/system-monitor", "network"),
    ("stock", "@fuyu/stock", "main"),
    ("@fuyu/stock", "@fuyu/stock", "main"),
    ("@fuyu/weather", "@fuyu/weather", "card"),
    ("@fuyu/world-clock", "@fuyu/world-clock", "world-clock"),
];

pub fn owner(old: &str) -> Option<(&'static str, &'static str)> {
    TABLE.iter().find(|(name, ..)| *name == old).map(|&(_, plugin, widget)| (plugin, widget))
}

pub fn owner_of(old: &str, plugin: Option<&str>) -> Option<(&'static str, &'static str)> {
    owner(old).or_else(|| plugin.and_then(owner))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use super::*;

    fn declared() -> BTreeSet<(String, String)> {
        let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        let mut found = BTreeSet::new();
        for folder in fs::read_dir(plugins).unwrap().flatten() {
            let Ok(manifest) = fs::read_to_string(folder.path().join("Cargo.toml")) else { continue };
            let Some(plugin) = manifest.lines().find_map(|line| line.strip_prefix("id = \"")?.strip_suffix('"')) else {
                continue;
            };
            for line in manifest.lines() {
                if let Some((_, rest)) = line.split_once("kind = \"widget/v2\", id = \"")
                    && let Some((widget, _)) = rest.split_once('"')
                {
                    found.insert((plugin.to_owned(), widget.to_owned()));
                }
            }
        }
        found
    }

    #[test]
    fn the_cards_of_the_old_home_page_that_have_a_successor_find_it() {
        let expected = [
            ("today", "@fuyu/daily-widgets", "today"),
            ("streak", "@fuyu/daily-widgets", "streak"),
            ("habits", "@fuyu/daily-widgets", "habits"),
            ("water", "@fuyu/daily-widgets", "water"),
            ("note", "@fuyu/daily-widgets", "note"),
            ("sun", "@fuyu/daily-widgets", "sun"),
            ("year-progress", "@fuyu/daily-widgets", "year-progress"),
            ("countdown", "@fuyu/countdown", "card"),
            ("world-clock", "@fuyu/world-clock", "world-clock"),
            ("todos", "@fuyu/todos", "today"),
            ("weather", "@fuyu/weather", "card"),
            ("world-clock-desktop", "@fuyu/world-clock", "world-clock"),
            ("system-status", "@fuyu/system-monitor", "system-status"),
            ("network", "@fuyu/system-monitor", "network"),
            ("stock", "@fuyu/stock", "main"),
            ("@fuyu/stock", "@fuyu/stock", "main"),
            ("@fuyu/weather", "@fuyu/weather", "card"),
            ("@fuyu/world-clock", "@fuyu/world-clock", "world-clock"),
        ];
        for (old, plugin, widget) in expected {
            assert_eq!(owner(old), Some((plugin, widget)), "{old}");
        }
        for gone in ["battery", "pomodoro", "focus-stats", "next-meeting", "timer"] {
            assert_eq!(owner(gone), None, "{gone}");
        }
    }

    #[test]
    fn a_card_from_the_market_is_known_by_its_own_name_or_by_its_plugin() {
        let weather = Some(("@fuyu/weather", "card"));
        assert_eq!(owner_of("@fuyu/weather", Some("@fuyu/weather")), weather);
        assert_eq!(owner_of("card-of-old", Some("@fuyu/weather")), weather);
        let clock = owner_of("world-clock-desktop", Some("@fuyu/world-clock"));
        assert_eq!(clock, Some(("@fuyu/world-clock", "world-clock")));
        assert_eq!(owner_of("card", Some("@someone/else")), None);
        assert_eq!(owner_of("card", None), None);
    }

    #[test]
    fn every_widget_named_as_a_successor_is_declared_by_its_plugin() {
        let declared = declared();
        for (old, plugin, widget) in TABLE {
            assert!(declared.contains(&(plugin.to_owned(), widget.to_owned())), "{old}: {plugin} {widget}");
        }
    }
}
