use app_kit::form::{Control, Value};
use fuyu_api::SettingKind;
use serde_json::json;

use super::*;
use crate::{Entry, spec, tests::{entry, hosts, setting}};

fn shown(entry: &Entry, lang: Lang) -> app_kit::form::Field {
    let sections = spec::sections(std::slice::from_ref(entry), lang);
    sections.into_iter().flat_map(|(_, section)| section.fields).find(|row| row.key.ends_with("hosts")).unwrap()
}

fn drafted(value: Json, lang: Lang) -> (String, Vec<String>) {
    let mut one = entry("first", vec![hosts()]);
    one.values.drafts.insert("hosts".into(), value);
    let row = shown(&one, lang);
    let Control::Records { rows, .. } = &row.control else { panic!("a table") };
    let cells = rows.iter().flat_map(|row| &row.cells).filter(|cell| !cell.wrong.is_empty())
        .map(|cell| format!("{} {}", cell.title, cell.wrong)).collect();
    (row.wrong.to_string(), cells)
}

#[test]
fn every_cell_that_does_not_fit_says_why_on_the_spot() {
    let table = json!([
        {"id": "a", "name": "one", "site": "https://a.example", "port": 1},
        {"id": "b", "name": "", "site": "a.example", "port": 0},
        {"id": "c", "name": "one", "site": "https://c.example", "port": 1},
    ]);
    let (all, cells) = drafted(table, Lang::Zh);
    assert_eq!(all, "有 4 处要改，改好就存");
    assert_eq!(cells, [
        "中name 还没填", "中site 要写完整网址，像 https://example.com", "中port 要在 1 到 9 之间", "中name 和第 1 行一样了，换一个",
    ]);
    assert_eq!(drafted(json!([]), Lang::Zh).0, "至少要 1 行，还差 1 行，加够才会存");
    assert_eq!(drafted(json!([]), Lang::En).0, "At least 1 needed. Add 1 more to save");
}

#[test]
fn rows_are_named_after_what_is_in_them_and_never_after_their_id() {
    let mut one = entry("first", vec![hosts()]);
    one.values.drafts.insert("hosts".into(), json!([{"id": "row-1", "name": "rack"}, {"id": "row-2", "name": ""}]));
    let Control::Records { rows, .. } = shown(&one, Lang::Zh).control else { panic!("a table") };
    assert_eq!(rows.iter().map(|row| row.name.as_ref()).collect::<Vec<_>>(), ["1 · rack", "第 2 行"]);
}

#[test]
fn edits_follow_the_declared_columns_and_the_most_rows() {
    let field = hosts();
    let mut table = field.default.clone();
    for _ in 0..2 {
        table = edited(&field, &table, &RecordEdit::Add).unwrap();
    }
    assert!(edited(&field, &table, &RecordEdit::Add).is_none());
    let ids: Vec<SharedString> = table.as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap().to_owned().into()).collect();
    let moved = edited(&field, &table, &RecordEdit::Move(ids[2].clone(), ids[0].clone())).unwrap();
    assert_eq!(moved[0]["id"], table[2]["id"]);
    assert_eq!((&moved[1]["id"], &moved[2]["id"]), (&table[0]["id"], &table[1]["id"]));
    let cell = |column: &'static str| RecordEdit::Cell { id: ids[0].clone(), column: column.into(), value: Value::Text("x".into()) };
    assert_eq!(edited(&field, &table, &cell("name")).unwrap()[0]["name"], json!("x"));
    assert!(edited(&field, &table, &cell("id")).is_none());
    assert!(edited(&field, &table, &cell("unknown")).is_none());
}

#[test]
fn columns_a_plugin_no_longer_declares_are_left_out_when_saving() {
    let field = hosts();
    let old = json!([{"id": "a", "name": "one", "gone": true}]);
    assert_eq!(declared(&field, old.clone()), json!([{"id": "a", "name": "one"}]));
    assert!(can_mend(&field, &old));
    assert!(!can_mend(&field, &json!([{"id": "a"}, {"id": "a"}])));
    assert!(!can_mend(&field, &json!("text")));
    assert!(!can_mend(&setting("plain", SettingKind::List, json!([])), &json!([])));
}
