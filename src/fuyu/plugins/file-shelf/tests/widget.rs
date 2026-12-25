mod support;

use std::collections::BTreeMap;

use file_shelf::widget::{ALL, MORE, WIDGET, WIDGET_LIST, fits, widget};
use file_shelf::{Act, FileShelf, LIST, SEARCH};
use fuyu_plugin::api::{Contract, Inbound, Outbound, PROTOCOL, Start, UserAct, raw};
use fuyu_plugin::fake::{Fake, LOCALES};
use fuyu_plugin::view::{Action, Node, Size, Tone};
use fuyu_plugin::{Env, Frame, Point, Runtime, Row, Surface};
use fuyu_system_data::fs::{self, FsV1, Kind, Stat, Status};
use serde_json::{Value, json};

use support::{World, drop_in, id_of, page, says};

const MANY: [&str; 6] = [
    "C:/a.txt",
    "C:/b.txt",
    "C:/c.txt",
    "C:/d.txt",
    "C:/e.txt",
    "C:/f.txt",
];
const SIZES: [(u32, u32); 4] = [(96, 98), (212, 98), (212, 226), (444, 98)];

fn place() -> Surface {
    Surface::new(Point::Widget, WIDGET)
}

fn rows(tree: &Node) -> Vec<Row> {
    match tree {
        Node::List(list) => list.rows.clone(),
        Node::Stack(stack) => stack.children.iter().flat_map(rows).collect(),
        _ => Vec::new(),
    }
}

fn row_names(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|row| row.title.iter().map(|s| s.text.as_str()).collect()).collect()
}

fn render_at(state: &Value, locale: &str, wide: u32, tall: u32) -> Node {
    let mut runtime = Runtime::<FileShelf>::default();
    let start = Start {
        id: 1,
        protocol: PROTOCOL,
        settings: BTreeMap::new(),
        state: Some(raw(state).unwrap()),
        memory: None,
        locale: locale.to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    };
    let out = runtime.turn(vec![
        Ok(Inbound::Start(Box::new(start))),
        Ok(Inbound::Render {
            id: 2,
            surface: place(),
            frame: Frame { width: wide, height: tall, dark: true },
        }),
    ]);
    out.into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 2, body } => Some(serde_json::from_str(body.get()).unwrap()),
            _ => None,
        })
        .unwrap()
}

fn estimated_tall(tree: &Node) -> u32 {
    let Node::Stack(stack) = tree else { panic!("expected stack") };
    let mut total = 0_u32;
    for child in &stack.children {
        match child {
            Node::Text(_) => total += 24,
            Node::List(list) => {
                for row in &list.rows {
                    let row_px = match row.lead.as_deref() {
                        Some(Node::Icon(icon)) if matches!(icon.size, Size::Xl | Size::L) => 48,
                        Some(Node::Image(img)) if img.width > 20 => 48,
                        _ => 40,
                    };
                    total += row_px;
                }
            }
            _ => total += 24,
        }
    }
    total
}

#[test]
fn manifest_declares_all_four_widget_sizes_and_settings() {
    let line = include_str!("../Cargo.toml").lines().find(|l| l.contains("widget/v2")).unwrap();
    for part in [r#"id = "shelf""#, r#""s""#, r#""m""#, r#""l""#, r#""w""#, "settings = true"] {
        assert!(line.contains(part), "missing {part} in {line}");
    }
}

#[test]
fn files_are_dropped_dragged_opened_and_revealed_on_the_widget() {
    let world = World::with(&MANY[..3]);
    let mut fake = world.fake().setting("removeAfterDragOut", true).start();
    fake.show(&place());
    assert!(fake.texts(&place()).contains(&"把文件拖到这里".to_owned()));

    fake.drop_files(&place(), WIDGET_LIST, &MANY[..3]);
    fake.pass(1);
    let c_id = id_of(&fake, "c.txt");
    fake.show(&page());
    fake.pick_row(&page(), LIST, &[&c_id], "置顶");

    let shown = rows(&fake.render(&place()));
    assert_eq!(row_names(&shown), ["c.txt", "a.txt", "b.txt"]);

    fake.click(&place(), "打开");
    assert_eq!(world.shell.opened(), ["C:/c.txt"]);
    fake.click(&place(), "打开所在文件夹");
    assert_eq!(world.shell.revealed(), [["C:/c.txt"]]);

    fake.tap(&place(), &shown[0].id);
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);

    let a_id = id_of(&fake, "a.txt");
    fake.drag_out(&place(), WIDGET_LIST, &[&c_id, &a_id]);
    assert_eq!(row_names(&rows(&fake.render(&place()))), ["c.txt", "b.txt"]);

    fake.change_settings(BTreeMap::from([("removeAfterDragOut".into(), json!(false))]));
    let b_id = id_of(&fake, "b.txt");
    fake.drag_out(&place(), WIDGET_LIST, &[&b_id]);
    assert_eq!(row_names(&rows(&fake.render(&place()))), ["c.txt", "b.txt"]);
}

#[test]
fn all_four_sizes_fit_within_their_height_for_zero_one_two_five_six_and_hundred_files() {
    for count in [0_usize, 1, 2, 5, 6, 100] {
        let paths: Vec<String> = (0..count).map(|at| format!("C:/bulk/report_{at:03}.txt")).collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let world = World::with(&refs);
        let mut fake = world.fake().start();
        if !refs.is_empty() {
            drop_in(&mut fake, &refs);
        }
        for (wide, tall) in SIZES {
            let tree = widget(fake.plugin(), wide, tall, &Env::default());
            assert!(
                estimated_tall(&tree) <= tall,
                "count={count} size={wide}x{tall} tall={}",
                estimated_tall(&tree)
            );
            let serialized = serde_json::to_vec(&tree).unwrap();
            assert!(serialized.len() < 256 * 1024);
        }
    }

    let world = World::with(&MANY);
    let fake = world.pinned(&MANY);
    let medium = rows(&widget(fake.plugin(), 212, 98, &Env::default()));
    assert_eq!(medium.len(), 2);
    assert!(medium.iter().all(|row| row.id != MORE), "two-row widget does not spend a row on more");

    let wide = rows(&widget(fake.plugin(), 444, 98, &Env::default()));
    assert_eq!(wide.len(), 2);

    let large_six = rows(&widget(fake.plugin(), 212, 226, &Env::default()));
    assert_eq!(large_six.len(), 5);
    assert_eq!(large_six[4].id, MORE);

    let world_five = World::with(&MANY[..5]);
    let fake_five = world_five.pinned(&MANY[..5]);
    let large_five = rows(&widget(fake_five.plugin(), 212, 226, &Env::default()));
    assert_eq!(large_five.len(), 5);
    assert!(large_five.iter().all(|row| row.id != MORE));

    assert_eq!([fits(1, 98), fits(2, 98), fits(5, 98), fits(5, 226), fits(6, 226)], [1, 2, 2, 5, 4]);
}

#[test]
fn small_and_more_rows_open_the_page_and_both_languages_format_counts() {
    let state_one = json!({
        "imported": true,
        "shelf": { "items": [{"id": "f0", "path": "C:/a.txt", "pinned": true}] }
    });
    assert_eq!(row_names(&rows(&render_at(&state_one, "en", 96, 98))), ["1 file"]);
    assert_eq!(row_names(&rows(&render_at(&state_one, "zh-CN", 96, 98))), ["1 个文件"]);

    let state_six = json!({
        "imported": true,
        "shelf": {
            "items": [
                {"id": "f0", "path": "C:/a.txt", "pinned": true},
                {"id": "f1", "path": "C:/b.txt", "pinned": true},
                {"id": "f2", "path": "C:/c.txt", "pinned": true},
                {"id": "f3", "path": "C:/d.txt", "pinned": true},
                {"id": "f4", "path": "C:/e.txt", "pinned": true},
                {"id": "f5", "path": "C:/f.txt", "pinned": true}
            ]
        }
    });
    assert_eq!(row_names(&rows(&render_at(&state_six, "en", 96, 98))), ["6 files"]);
    assert_eq!(row_names(&rows(&render_at(&state_six, "zh-CN", 96, 98))), ["6 个文件"]);
    assert_eq!(row_names(&rows(&render_at(&state_six, "en", 212, 226)))[4], "2 more");
    assert_eq!(row_names(&rows(&render_at(&state_six, "zh-CN", 212, 226)))[4], "还有 2 个");

    let world = World::with(&MANY[..2]);
    let mut fake = world
        .fake()
        .locale("en")
        .state(json!({
            "imported": true,
            "shelf": {
                "items": [
                    {"id": "f0", "path": "C:/a.txt", "pinned": true},
                    {"id": "f1", "path": "C:/b.txt", "pinned": true},
                    {"id": "f2", "path": "C:/missing.txt", "pinned": true}
                ]
            }
        }))
        .start();
    fake.show(&place());
    assert!(fake.texts(&place()).is_empty() || !fake.texts(&place()).contains(&"Drop files here".to_owned()));
    let small = rows(&widget(fake.plugin(), 96, 98, &Env::default()));
    assert_eq!((small.len(), small[0].id.as_str(), small[0].files.len()), (1, ALL, 2));

    fake.act(
        &place(),
        UserAct { action: Action::of(&Act::Page), list: Some(WIDGET_LIST.to_owned()), row: Some(MORE.to_owned()), value: None },
    );
    fake.act(
        &place(),
        UserAct { action: Action::of(&Act::Page), list: Some(WIDGET_LIST.to_owned()), row: Some(ALL.to_owned()), value: None },
    );
    assert_eq!(world.island.asked().len(), 2);
}

#[test]
fn missing_unreachable_and_long_names_behave_and_open_failure_shows_on_the_widget() {
    let long_name = format!("C:/docs/{}.exe", "very_long_report_name_".repeat(12));
    let world = World::default();
    world.shell.refuse(&[".exe"]);
    let mut fake = world.without_fs().setting("removeMissing", false).start();
    fake.show(&place());
    fake.drop_files(&place(), WIDGET_LIST, &[long_name.as_str(), "//nas/share/away.txt", "C:/gone.txt"]);

    let status = |state: fs::State| Status { state, kind: Some(Kind::File), link: false, size: 10, modified_ms: None, others_can_write: None, real: None, remote: false };
    let call = fake.calls().iter().rev().find(|c| c.service == FsV1::NAME && c.method == "stat").unwrap().id;
    fake.reply(call, &vec![status(fs::State::Present), status(fs::State::Unreachable), status(fs::State::Present)]);

    let check_call = fake.calls().iter().rev().find(|c| c.service == FsV1::NAME && c.method == "stat").unwrap().id;
    let asked = serde_json::from_value::<Stat>(
        fake.calls().iter().find(|c| c.id == check_call).unwrap().body.clone(),
    )
    .unwrap();
    assert_eq!(asked.paths.len(), 3);
    fake.reply(check_call, &vec![status(fs::State::Present), status(fs::State::Unreachable), status(fs::State::Missing)]);

    let shown = rows(&fake.render(&place()));
    assert_eq!(shown.len(), 3);
    assert_eq!(shown[0].files.len(), 1);
    assert_eq!((shown[1].title[0].tone, shown[1].files.is_empty(), shown[1].buttons.is_empty()), (Tone::Dim, true, true));
    assert_eq!((shown[2].title[0].tone, shown[2].files.is_empty(), shown[2].buttons.is_empty()), (Tone::Dim, true, true));

    let exe_id = shown[0].id.clone();
    fake.act(
        &place(),
        UserAct { action: Action::of(&Act::Open), list: Some(WIDGET_LIST.to_owned()), row: Some(exe_id), value: None },
    );
    let open_stat = fake.calls().iter().rev().find(|c| c.service == FsV1::NAME && c.method == "stat").unwrap().id;
    fake.reply(open_stat, &vec![status(fs::State::Present)]);
    let widget_texts = fake.texts(&place());
    assert!(widget_texts.iter().any(|t| t.contains("程序不能从这里打开")), "{widget_texts:?}");
    let tree = widget(fake.plugin(), 212, 226, &Env::default());
    assert!(estimated_tall(&tree) <= 226);
}

#[test]
fn page_search_filter_peek_and_notices_stay_independent_from_widget_visibility() {
    let world = World::with(&["C:/alpha.txt", "C:/beta.txt"]);
    world.shell.refuse(&[".txt"]);
    let mut fake = world.holding(&["C:/alpha.txt", "C:/beta.txt"]);
    fake.show(&place());

    let beta_id = id_of(&fake, "beta.txt");
    fake.pick_row(&page(), LIST, &[&beta_id], "置顶");
    fake.type_into(&page(), SEARCH, "beta");
    fake.act(&page(), UserAct { action: Action::of(&Act::Filter), value: Some(json!("pinned")), ..UserAct::default() });
    assert_eq!(support::titles(&mut fake), ["beta.txt"]);
    let widget_rows = rows(&fake.render(&place()));
    assert_eq!(row_names(&widget_rows), ["beta.txt", "alpha.txt"]);

    drop_in(&mut fake, &["C:/beta.txt"]);
    says(&mut fake, "已在列表中");
    fake.peek(&page(), LIST, &beta_id, true);
    says(&mut fake, "C:\\beta.txt");

    fake.hide(&place());
    says(&mut fake, "已在列表中");
    says(&mut fake, "C:\\beta.txt");

    fake.show(&place());
    fake.click(&place(), "打开");
    assert!(fake.texts(&place()).iter().any(|t| t.contains("程序不能从这里打开")));
    fake.hide(&page());
    assert!(fake.texts(&place()).iter().any(|t| t.contains("程序不能从这里打开")));
    assert!(fake.plugin().screen.notice.is_none() && fake.plugin().screen.peek.is_none());
}

#[test]
fn widget_passes_shared_surface_audit_in_both_languages() {
    for locale in LOCALES {
        let empty_world = World::default();
        let mut empty_fake: Fake<FileShelf> = empty_world.fake().locale(locale).start();
        empty_fake.show(&place());
        empty_fake.audit(&place());

        let world = World::with(&["C:/docs/report.pdf", "C:/docs/photo.png"]);
        world.shell.refuse(&[".pdf"]);
        let mut fake = world
            .fake()
            .locale(locale)
            .setting("removeMissing", false)
            .state(json!({
                "imported": true,
                "shelf": {
                    "items": [
                        {"id": "f0", "path": "C:/docs/report.pdf", "pinned": true},
                        {"id": "f1", "path": "C:/docs/photo.png"},
                        {"id": "f2", "path": "C:/docs/vanished.txt"}
                    ]
                }
            }))
            .start();
        fake.show(&place());
        fake.audit(&place());

        let open_label = if locale == "en" { "Open" } else { "打开" };
        fake.click(&place(), open_label);
        fake.audit(&place());
    }
}
