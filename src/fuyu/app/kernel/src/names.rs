const LONGEST: usize = 64;
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

fn plain(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default();
    let port = stem.len() == 4
        && (stem.starts_with("com") || stem.starts_with("lpt"))
        && stem.ends_with(|last: char| last.is_ascii_digit());
    !part.is_empty()
        && part.len() <= LONGEST
        && part.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
        })
        && part.starts_with(|first: char| first.is_ascii_alphanumeric())
        && !part.ends_with('.')
        && !DEVICES.contains(&stem)
        && !port
}

pub fn is_plugin_id(id: &str) -> bool {
    id.strip_prefix('@')
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(author, name)| plain(author) && plain(name))
}

pub fn is_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= LONGEST
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-+.".contains(&byte))
        && version.starts_with(|first: char| first.is_ascii_digit())
        && !version.ends_with('.')
}

pub fn family(service: &str) -> &str {
    match service.rsplit_once("/v") {
        Some((name, version))
            if !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            name
        }
        _ => service,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_id_is_always_a_safe_folder_name() {
        for id in ["@a/b", "@tix-xin/note_2.x", "@0/0"] {
            assert!(is_plugin_id(id), "{id}");
        }
        for id in [
            "",
            "a",
            "a/b",
            "@a",
            "@a/",
            "@/b",
            "@a/b/c",
            "@A/b",
            "@a/..",
            "@../b",
            "@a/b.",
            "@a/con",
            "@a/nul.txt",
            "@a/com1",
            "@a/b c",
            "@a/b\\c",
            "@a/-b",
            "@a/字",
        ] {
            assert!(!is_plugin_id(id), "{id}");
        }
        assert!(is_version("1.2.0-beta.1+5") && is_version("0"));
        assert!(!is_version("") && !is_version("..") && !is_version("1/2") && !is_version("v1"));
    }

    #[test]
    fn two_versions_of_a_service_are_the_same_thing() {
        assert_eq!(family("translator/v1"), "translator");
        assert_eq!(family("translator/v12"), "translator");
        assert_eq!(family("@a/b/c"), "@a/b/c");
        assert_eq!(family("odd/v"), "odd/v");
        assert_eq!(family("odd/vx1"), "odd/vx1");
    }
}
