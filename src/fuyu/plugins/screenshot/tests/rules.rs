use screenshot::redact::sensitive;
use screenshot::save::{Origin, stem};

fn hidden(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    sensitive(&chars).into_iter().map(|range| chars[range].iter().collect()).collect()
}

#[test]
fn mail_phones_and_addresses_are_found() {
    assert_eq!(hidden("write to a.b+c@example.co.uk today"), ["a.b+c@example.co.uk"]);
    assert_eq!(hidden("me @ example.org."), ["me @ example.org"]);
    assert_eq!(hidden("电话 13812345678。"), ["13812345678"]);
    assert_eq!(hidden("+86 138-1234-5678"), ["+86 138-1234-5678"]);
    assert_eq!(hidden("call +1 (415) 555-2671 now"), ["+1 (415) 555-2671"]);
    assert_eq!(hidden("host 192.168.1.20 and 2001:db8:0:0:0:0:2:1"), ["192.168.1.20", "2001:db8:0:0:0:0:2:1"]);
}

#[test]
fn keys_labelled_values_and_long_random_runs_are_found() {
    let cases = [
        "sk-ant-api03-abcdefghijklmnop",
        "ghp_abcdefghijklmnopqrstuvwx",
        "github_pat_11ABCDEFG0abcdefghijk",
        "AKIAIOSFODNN7EXAMPLE",
        "xoxb-1234567890-abc",
        "eyJhbGciOiJIUzI1.eyJzdWIiOiIxMjM0.SflKxwRJSM",
        "Zm9vYmFyQmF6UXV4MTIzNDU2Nzg5MGFiY2Rl",
    ];
    for case in cases {
        assert_eq!(hidden(&format!("x {case} y")), [case], "{case}");
    }
    assert_eq!(hidden("API Key: abcd1234"), ["abcd1234"]);
    assert_eq!(hidden("密码：hunter2222，好"), ["hunter2222"]);
    assert_eq!(hidden("token=abcdef"), ["abcdef"]);
}

#[test]
fn ordinary_text_is_left_alone() {
    for text in ["version 1.2.3", "2027-01-15 10:20", "the secret is out", "sk-short", "a@b", "price 13812", "300.300.300.300", "1.2.3.4.5"] {
        assert!(hidden(text).is_empty(), "{text}: {:?}", hidden(text));
    }
}

#[test]
fn file_names_are_cleaned_like_before() {
    let at = 1_800_000_000_000;
    let none = Origin::default();
    let stem = |template: &str| stem(template, at, &none);
    assert_eq!(stem(""), "Fuyu_2027-01-15_08-00-00");
    assert_eq!(stem("shot {app} {title} {date}"), "shot 2027-01-15");
    assert_eq!(stem("a<b>:c__d.."), "abc_d");
    assert_eq!(stem("con"), "con_");
    assert_eq!(stem("lpt3.old"), "lpt3.old_");
    assert_eq!(stem("???"), "Fuyu_2027-01-15_08-00-00");
    assert_eq!(stem(&"x".repeat(200)).chars().count(), 120);
}

#[test]
fn the_program_and_title_in_front_can_name_a_file() {
    let at = 1_800_000_000_000;
    let origin = Origin { app: "Code".to_owned(), title: "a/b: notes?".to_owned() };
    assert_eq!(stem("{app}_{title}_{date}", at, &origin), "Code_ab notes_2027-01-15");
    assert_eq!(stem("{title}", at, &Origin::default()), "Fuyu_2027-01-15_08-00-00");
}
