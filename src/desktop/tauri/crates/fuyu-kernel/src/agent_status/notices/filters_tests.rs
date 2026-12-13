use serde_json::json;

use super::super::detect::tests::session;
use super::*;

fn at(cwd: Option<&str>) -> AgentSessionSummary {
    let mut session = session("a", "running");
    session.cwd = cwd.map(str::to_owned);
    session
}

fn folder(value: &str) -> SessionFilter {
    SessionFilter::Folder(folder_key(value))
}

#[test]
fn a_folder_rule_hides_the_folder_and_its_subfolders_whatever_the_slashes_and_case() {
    let rule = folder("E:\\Projects\\Scratch\\");
    assert!(rule.hides(&at(Some("e:/projects/scratch"))));
    assert!(rule.hides(&at(Some("E:\\Projects\\scratch\\sub\\dir"))));
    assert!(!rule.hides(&at(Some("E:\\Projects\\scratch-two"))));
    assert!(!rule.hides(&at(None)));
}

#[test]
fn a_folder_rule_with_a_star_matches_throwaway_folders() {
    let rule = folder("*/agy-title-*");
    assert!(rule.hides(&at(Some("/private/var/folders/x1/T/agy-title-hTE0sa"))));
    assert!(rule.hides(&at(Some("C:\\Users\\me\\AppData\\Local\\Temp\\agy-title-Q9zk2p\\sub"))));
    assert!(!rule.hides(&at(Some("/Users/me/projects/agy-title"))));
    assert!(!rule.hides(&at(Some("/Users/me/projects/fuyu"))));
    assert!(folder("*/a.b(c)").hides(&at(Some("/Users/me/a.b(c)"))));
    assert!(!folder("*/a.b(c)").hides(&at(Some("/Users/me/axb(c)"))));
    assert!(!folder("*").hides(&at(Some("/Users/me/fuyu"))), "a bare * does not hide every session");
    assert!(!folder("*/*").hides(&at(Some("/Users/me/fuyu"))));
    assert!(folder("/a*c").hides(&at(Some("/abc/d"))));
    assert!(!folder("/a*c").hides(&at(Some("/abcd"))));
}

#[test]
fn a_text_rule_matches_the_title_or_the_latest_prompt_ignoring_case() {
    let rule = SessionFilter::parse_all(Some(r#"[{"kind":"prompt","value":" /LOOP "}]"#)).remove(0);
    let said = |title: &str, prompt: Option<&str>| {
        let mut session = session("a", "running");
        (session.title, session.last_prompt) = (Some(title.to_owned()), prompt.map(str::to_owned));
        session
    };
    assert!(rule.hides(&said("/loop check CI", None)));
    assert!(rule.hides(&said("fix login", Some("run /loop 5m"))));
    assert!(!rule.hides(&said("fix login", Some("write tests"))));
}

#[test]
fn only_well_formed_and_distinct_rules_are_read() {
    assert!(SessionFilter::parse_all(None).is_empty());
    assert!(SessionFilter::parse_all(Some("\"oops\"")).is_empty());
    let saved = json!([
        { "kind": "folder", "value": " C:\\a " }, { "kind": "folder", "value": "c:/A/" }, { "kind": "prompt", "value": "" },
        { "kind": "other", "value": "x" }, { "kind": "prompt", "value": "Loop" }, { "kind": "prompt", "value": "loop" }, null,
    ]);
    assert_eq!(SessionFilter::parse_all(Some(&saved.to_string())), [SessionFilter::Folder("c:/a".into()), SessionFilter::Prompt("loop".into())]);
    let many: Vec<_> = (0..60).map(|index| json!({ "kind": "prompt", "value": format!("r{index}") })).collect();
    assert_eq!(SessionFilter::parse_all(Some(&json!(many).to_string())).len(), MAX_FILTERS);
}
