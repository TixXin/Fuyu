use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemPermission {
    pub kind: &'static str,
    pub granted: bool,
}

pub const PAGES: [(&str, &str); 3] = [
    ("accessibility", "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"),
    ("screenRecording", "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"),
    ("pasteboard", "x-apple.systempreferences:com.apple.preference.security?Privacy_Pasteboard"),
];

pub fn page_for(kind: &str) -> Option<&'static str> {
    PAGES.iter().find(|(name, _)| *name == kind).map(|(_, page)| *page)
}

pub fn pasteboard_access_name(behavior: isize) -> &'static str {
    match behavior {
        1 => "ask",
        2 => "allow",
        3 => "deny",
        _ => "default",
    }
}

#[cfg(test)]
mod tests {
    use super::pasteboard_access_name;

    #[test]
    fn pasteboard_access_names_follow_the_appkit_values() {
        assert_eq!([0, 1, 2, 3, 9].map(pasteboard_access_name), ["default", "ask", "allow", "deny", "default"]);
    }
}
