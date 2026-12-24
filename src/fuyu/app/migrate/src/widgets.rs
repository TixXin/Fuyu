pub fn owner(old: &str) -> Option<(&'static str, &'static str)> {
    match old {
        "actions" => Some(("@fuyu/actions", "picked")),
        "launcher" => Some(("@fuyu/launcher", "quick")),
        "levels" => Some(("@fuyu/system-indicators", "levels")),
        _ => None,
    }
}
