use actions::{Fault, Regex};

#[test]
fn the_patterns_of_the_old_app_mean_the_same() {
    let cases: &[(&str, &str, bool)] = &[
        (r"^(?=[\s\S]{8})(?:[A-Za-z0-9+/]{4})+(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$", "SGVsbG8sIOa1ruWxvyE=", true),
        (r"^(?!-?\d{9,13}$)[\s\S]*$", "1700000000", false),
        (r"(?<=\$)\d+(?!\d)", "cost $42", true),
        (r"(?<!\$)\b\d+", "$42", false),
        (r"^(a|b)\1$", "bb", true),
        (r"^(a|b)\1$", "ab", false),
        (r"^\s*-?\d{1,2}?x$", " 12x", true),
        (r"[^\w\s]", "abc 1_", false),
        (r"\bcat\b", "concat", false),
        (r"^浮.$", "浮屿", true),
        (r"(?<year>\d{4})-\k<year>", "2026-2026", true),
    ];
    for (pattern, text, expected) in cases {
        let regex = Regex::new(pattern, false).unwrap_or_else(|fault| panic!("{pattern}: {fault:?}"));
        assert_eq!(regex.test(text), Ok(*expected), "{pattern} on {text:?}");
    }
}

#[test]
fn a_broken_pattern_is_refused() {
    for pattern in ["(", "[a", "a)", "*a", "a{2,1}"] {
        assert!(matches!(Regex::new(pattern, false), Err(Fault::Pattern(_))), "{pattern}");
    }
}

#[test]
fn a_pattern_that_would_hang_is_given_up() {
    let text = format!("{}!", "a".repeat(40));
    for pattern in ["^(a+)+$", "^(a|a)*$", "(.*a){20}$"] {
        let regex = Regex::new(pattern, false).expect("pattern");
        assert_eq!(regex.test(&text), Err(Fault::TooSlow), "{pattern}");
    }
}

#[test]
fn a_long_text_does_not_overflow() {
    let regex = Regex::new("^(?:a|b)*$", false).expect("pattern");
    assert_eq!(regex.test(&"ab".repeat(20_000)), Ok(true));
}

#[test]
fn replacing_keeps_the_groups() {
    let regex = Regex::new(r"(\d+)-(\d+)", false).expect("pattern");
    assert_eq!(regex.replace_all("1-2 and 3-4", "$2-$1 ($&)", 1000), Ok(Some("2-1 (1-2) and 4-3 (3-4)".into())));
}
