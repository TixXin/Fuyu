pub const PLUGIN_MARKET_INSTALL_EVENT: &str = "plugin-market-install-requested";
pub const SCHEME: &str = "fuyu";
const MAX_LINK_LENGTH: usize = 512;
const MAX_PLUGIN_NAME_LENGTH: usize = 214;

fn is_valid_part(part: &str) -> bool {
    let mut chars = part.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    if part == "." || part == ".." || part.contains("..") {
        return false;
    }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '~' | '-'))
}

pub fn parse_market_install_link(link: &str) -> Option<String> {
    if link.len() > MAX_LINK_LENGTH || link.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return None;
    }
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = rest.trim_end_matches('/').split('/');
    let (authority, action, raw_scope, name) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !authority.eq_ignore_ascii_case("market") || !action.eq_ignore_ascii_case("install") {
        return None;
    }
    package_name(raw_scope, name)
}

pub fn package_name(raw_scope: &str, name: &str) -> Option<String> {
    let scope = raw_scope.strip_prefix('@').unwrap_or(raw_scope);
    if !is_valid_part(scope) || !is_valid_part(name) {
        return None;
    }
    let normalized = format!("@{scope}/{name}");
    (normalized.len() <= MAX_PLUGIN_NAME_LENGTH).then_some(normalized)
}

pub fn find_in_args<I, S>(args: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().find_map(|arg| parse_market_install_link(arg.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::{find_in_args, parse_market_install_link};

    #[test]
    fn parses_valid_market_install_links_with_or_without_at_sign() {
        assert_eq!(parse_market_install_link("fuyu://market/install/@fuyu/weather"), Some("@fuyu/weather".into()));
        assert_eq!(parse_market_install_link("fuyu://market/install/fuyu/weather/"), Some("@fuyu/weather".into()));
        assert_eq!(parse_market_install_link("FUYU://Market/Install/@alice/my-plugin_1.0?from=site#top"), Some("@alice/my-plugin_1.0".into()));
        assert_eq!(find_in_args(["--foo", "fuyu://market/install/@fuyu/pomodoro"]), Some("@fuyu/pomodoro".into()));
    }

    #[test]
    fn rejects_invalid_schemes_paths_lengths_and_characters() {
        let too_long_url = format!("fuyu://market/install/@fuyu/{}", "a".repeat(520));
        let too_long_name = format!("fuyu://market/install/@fuyu/{}", "a".repeat(220));
        for raw in [
            "focusd://market/install/@fuyu/weather",
            "https://market/install/@fuyu/weather",
            "fuyu:market/install/@fuyu/weather",
            "fuyu://plugin/@fuyu/weather/callback",
            "fuyu://market/uninstall/@fuyu/weather",
            "fuyu://market/install/weather",
            "fuyu://market/install/@fuyu/",
            "fuyu://market/install/@/weather",
            "fuyu://market/install/@@fuyu/weather",
            "fuyu://market/install/@fuyu/weather/extra",
            "fuyu://market/install/@Fuyu/weather",
            "fuyu://market/install/@fuyu/Weather",
            "fuyu://market/install/@../weather",
            "fuyu://market/install/@fuyu/a..b",
            "fuyu://market/install/@fuyu/a b",
            "fuyu://market/install/@fuyu/a\nb",
            "fuyu://market/install/@-bad/weather",
            &too_long_url,
            &too_long_name,
        ] {
            assert_eq!(parse_market_install_link(raw), None, "{raw}");
        }
    }
}
