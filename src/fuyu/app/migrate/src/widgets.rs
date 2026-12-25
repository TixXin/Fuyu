pub fn owner(old: &str) -> Option<(&'static str, &'static str)> {
    match old {
        "actions" => Some(("@fuyu/actions", "picked")),
        "clipboard-recent" => Some(("@fuyu/clipboard-history", "recent")),
        "launcher" => Some(("@fuyu/launcher", "quick")),
        "lyrics" => Some(("@fuyu/lyrics", "lines")),
        "music" => Some(("@fuyu/music", "now")),
        "shelf" => Some(("@fuyu/file-shelf", "shelf")),
        "translate" => Some(("@fuyu/translation", "translate")),
        "unread" => Some(("@fuyu/messages", "unread")),
        "levels" => Some(("@fuyu/system-indicators", "levels")),
        _ => None,
    }
}
