use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{
    Broken, ChartKind, Columns, List, Node, Playhead, Sound, TABLE_LIMIT, TableCell, TimedNow, button, calendar, chart, check, column, moment,
    preview, row_item, series, table, table_column, table_row, text, textarea, timed_line, timed_text, timeline, waveform,
};
use fuyu_plugin::{Cx, Env, Plugin, Point, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Board {
    heard: Vec<String>,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Heard(String),
}

fn heard(word: &str) -> Act {
    Act::Heard(word.to_owned())
}

impl Plugin for Board {
    type Act = Act;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        column([
            Node::from(List::of("shots", [row_item("a", "图甲"), row_item("b", "图乙")]).grid(Columns::Count(2)).crosses(heard("moved")).takes(heard("files"))),
            table("apps", [table_column("name", "名字").sorts(), table_column("act", "操作")])
                .rows([table_row("x", [TableCell::from("甲应用"), TableCell::default().node(button("停掉").on(heard("stop")))]).on(heard("open"))])
                .picks(heard("chosen"))
                .on_sort(heard("sorted"))
                .on_width(heard("resized"))
                .into(),
            timeline("day", [moment("m", 1, "开会").on(heard("moment")).button(button("完成").on(heard("done")))]).into(),
            calendar("日程").on_pick(heard("day")).on_turn(heard("month")).into(),
            chart("占用", ChartKind::Line).series(series("CPU", [1.0, 2.0])).on_pick(heard("point")).into(),
            waveform("录音", Sound::Levels(vec![0.5])).into(),
            timed_text("歌词", [timed_line(0, "第一句"), timed_line(5_000, "第二句")], Playhead::At(0)).on_pick(heard("seek")).on_now(heard("now")).into(),
            preview("样子", 300, 100, column([Node::from(text("预览里的字")), button("摆设").into()])).into(),
        ])
        .into()
    }

    fn act(&mut self, Act::Heard(word): Act, cx: &mut Cx<Act>) {
        let row = cx.row().unwrap_or("-").to_owned();
        let value = cx.value::<serde_json::Value>().map_or_else(|| "-".to_owned(), |value| value.to_string());
        self.heard.push(format!("{word} {row} {value}"));
    }
}

fn page() -> Surface {
    Surface::new(Point::IslandPage, "board")
}

#[test]
fn what_a_user_does_on_the_new_widgets_reaches_the_plugin() {
    let mut fake = Fake::<Board>::new().start();
    fake.tap(&page(), "b");
    fake.move_row(&page(), "shots", "a", "", None);
    fake.drop_files(&page(), "shots", &["C:/a.png"]);
    fake.tap(&page(), "x");
    fake.click(&page(), "停掉");
    fake.choose(&page(), "apps", "x");
    fake.sort(&page(), "apps", "name", true);
    fake.resize(&page(), "apps", "name", Some(120.0));
    fake.tap(&page(), "m");
    fake.click(&page(), "完成");
    fake.pick_day(&page(), "日程", "2026-12-24");
    fake.turn_month(&page(), "日程", "2027-01");
    fake.pick_point(&page(), "占用", 1);
    fake.pick_line(&page(), "歌词", 1);
    fake.reach(&page(), "歌词", TimedNow::Line(1));
    let wanted = [
        r#"moved a {"before":null,"group":""}"#,
        r#"files - ["C:/a.png"]"#,
        "open x -",
        "stop x -",
        r#"chosen - ["x"]"#,
        r#"sorted - {"column":"name","down":true}"#,
        r#"resized - {"column":"name","wide":120.0}"#,
        "moment m -",
        "done m -",
        r#"day - "2026-12-24""#,
        r#"month - "2027-01""#,
        "point - 1",
        "seek - 5000",
        r#"now - {"line":1}"#,
    ];
    assert_eq!(fake.plugin().heard[..], wanted);
    let texts = fake.texts(&page());
    for wanted in ["名字", "甲应用", "开会", "第二句", "预览里的字"] {
        assert!(texts.iter().any(|text| text == wanted), "{wanted}: {texts:?}");
    }
}

#[test]
#[should_panic(expected = "没有按钮 摆设")]
fn nothing_inside_a_preview_can_be_pressed() {
    Fake::<Board>::new().start().click(&page(), "摆设");
}

#[test]
fn what_the_new_widgets_cannot_draw_is_refused() {
    let line = |at: usize| table_row(at.to_string(), ["格"]);
    let long: Node = table("t", [table_column("a", "甲")]).rows((0..=TABLE_LIMIT).map(line)).into();
    assert_eq!(check(&long), Err(Broken::TooManyLines));
    let twice: Node = table("t", [table_column("a", "甲")]).rows([line(1), line(1)]).into();
    assert_eq!(check(&twice), Err(Broken::DuplicateId("1".into())));
    let typed: Node = table("t", [table_column("a", "甲")]).rows([table_row("r", [TableCell::default().node(textarea("k", "字"))])]).into();
    assert!(matches!(check(&typed), Err(Broken::Misplaced(..))));
    let inner: Node = preview("p", 10, 10, List::of("l", [row_item("a", "甲")])).into();
    assert!(matches!(check(&inner), Err(Broken::Misplaced(..))));
    let in_row: Node = List::of("l", [row_item("a", "甲").extra(timeline("d", []))]).into();
    assert!(matches!(check(&in_row), Err(Broken::Misplaced(..))));
    assert!(matches!(check(&calendar("").into()), Err(Broken::Unnamed(_))));
    assert!(matches!(check(&chart("", ChartKind::Bars).into()), Err(Broken::Unnamed(_))));
}
