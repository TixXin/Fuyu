#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Locale {
    #[default]
    Chinese,
    English,
}

impl Locale {
    pub(crate) fn parse(value: &str) -> Self {
        if value.trim().trim_matches('"').to_ascii_lowercase().starts_with("en") {
            Self::English
        } else {
            Self::Chinese
        }
    }

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh-CN",
            Self::English => "en",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Locale;

    #[test]
    fn anything_that_is_not_english_reads_as_chinese() {
        for english in ["en", "en-US", "EN", "\"en\"", " en "] {
            assert_eq!(Locale::parse(english), Locale::English, "{english}");
        }
        for chinese in ["zh-CN", "ja", "", "\"zh-CN\""] {
            assert_eq!(Locale::parse(chinese), Locale::Chinese, "{chinese}");
        }
        assert_eq!([Locale::Chinese.code(), Locale::English.code()], ["zh-CN", "en"]);
    }
}
