use super::super::{old::OldBoard, size::WidgetSize};

fn read(text: &str) -> Option<Vec<(String, WidgetSize, bool)>> {
    let board = serde_json::from_str::<OldBoard>(text).ok()?;
    let items = board.items?.into_iter();
    Some(
        items
            .map(|item| (item.widget, item.size, item.new_page))
            .collect(),
    )
}

fn widgets(text: &str) -> Option<Vec<String>> {
    Some(read(text)?.into_iter().map(|(widget, ..)| widget).collect())
}

fn file(panels: &str) -> String {
    format!(r#"{{"version":1,"panels":[{panels}]}}"#)
}

#[test]
fn a_missing_or_broken_file_means_no_board() {
    let empty = r#"{"id":"p1","name":"Work","icon":"star","mode":"grid","items":[]}"#;
    let later = format!(r#"{{"version":2,"panels":[{empty}]}}"#);
    for text in [
        "",
        "null",
        "{",
        "[]",
        "7",
        &later,
        r#"{"version":1,"panels":"x"}"#,
        &file(""),
    ] {
        assert_eq!(read(text), None, "{text}");
    }
    assert_eq!(read(&file(empty)), Some(Vec::new()));
}

#[test]
fn broken_items_are_dropped_and_the_rest_are_kept() {
    let text = file(
        r#"{"name":"no id"},{"id":"a","name":7,"icon":"rocket","mode":"spiral","items":[{"widget":"todos","size":"l","x":16,"y":0,"w":31,"h":31},{"widget":"x","size":"huge"},{"size":"s"},{"widget":"","size":"s"},{"widget":"note","size":"m","x":"far","pageBreak":true},{"widget":"sun","size":"s","pageBreak":"yes"}]},{"id":"a","items":[]}"#,
    );
    let expected = [
        ("todos".to_owned(), WidgetSize::L, false),
        ("note".to_owned(), WidgetSize::M, true),
        ("sun".to_owned(), WidgetSize::S, false),
    ];
    assert_eq!(read(&text), Some(expected.to_vec()));
}

#[test]
fn the_fuyu_panel_wins_and_the_first_one_stands_in_for_it() {
    let one = r#"{"id":"p1","items":[{"widget":"a","size":"s"}]}"#;
    let two = r#"{"id":"fuyu","items":[{"widget":"b","size":"s"}]}"#;
    assert_eq!(
        widgets(&file(&format!("{one},{two}"))),
        Some(vec!["b".into()])
    );
    assert_eq!(widgets(&file(one)), Some(vec!["a".into()]));
}

#[test]
fn widgets_placed_by_hand_are_read_by_column_and_then_by_row() {
    let items = r#"[{"widget":"a","size":"s","x":40,"y":0},{"widget":"b","size":"s","x":0,"y":20.6},{"widget":"c","size":"s","x":-3,"y":2}]"#;
    let free = file(&format!(r#"{{"id":"fuyu","mode":"free","items":{items}}}"#));
    assert_eq!(
        widgets(&free),
        Some(vec!["c".into(), "b".into(), "a".into()])
    );
    let grid = file(&format!(r#"{{"id":"fuyu","mode":"grid","items":{items}}}"#));
    assert_eq!(
        widgets(&grid),
        Some(vec!["a".into(), "b".into(), "c".into()])
    );
}

#[test]
fn old_names_become_plugins_and_a_page_survives_the_loss_of_its_first_widget() {
    let text = file(
        r#"{"id":"fuyu","items":[{"widget":"music","size":"m"},{"widget":"gone","size":"s","pageBreak":true},{"widget":"@a/weather","size":"l"}]}"#,
    );
    let board: OldBoard = serde_json::from_str(&text).unwrap();
    let layout = board.layout(|widget| match widget {
        "music" => Some(("@b/music".into(), "now".into())),
        "@a/weather" => Some(("@a/weather".into(), "today".into())),
        _ => None,
    });
    let layout = layout.unwrap();
    let found: Vec<_> = layout
        .items
        .iter()
        .map(|item| {
            (
                item.plugin.as_str(),
                item.widget.as_str(),
                item.size,
                item.new_page,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("@b/music", "now", WidgetSize::M, false),
            ("@a/weather", "today", WidgetSize::L, true)
        ]
    );
    assert_eq!(layout.clone().cleaned(), layout);
}

#[test]
fn an_unreadable_old_file_gives_no_layout_and_an_emptied_one_gives_an_empty_layout() {
    let owner = |_: &str| None;
    assert!(OldBoard::default().layout(owner).is_none());
    let emptied: OldBoard = serde_json::from_str(&file(r#"{"id":"fuyu","items":[]}"#)).unwrap();
    assert!(emptied.layout(owner).unwrap().items.is_empty());
}

#[test]
fn an_old_board_of_which_nothing_is_known_gives_no_layout_and_one_known_widget_stays() {
    let items = r#"[{"widget":"todos","size":"m"},{"widget":"next-meeting","size":"m"},{"widget":"session-count","size":"m"}]"#;
    let text = file(&format!(r#"{{"id":"fuyu","items":{items}}}"#));
    let board: OldBoard = serde_json::from_str(&text).unwrap();
    assert_eq!(board.clone().layout(|_| None), None);
    let layout = board.layout(|widget| (widget == "next-meeting").then(|| ("@a/calendar".into(), "next".into())));
    let found: Vec<_> = layout.unwrap().items.into_iter().map(|item| item.widget).collect();
    assert_eq!(found, ["next"]);
}
