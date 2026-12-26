use fuyu_plugin::api::Edit;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Button, List, SendWhen, button, column, input, list, row_item, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Row, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Drawer {
    deleted: Vec<String>,
    draft: String,
    drafts: u32,
    entered: String,
    opened_in: String,
    gone: bool,
}

#[derive(Serialize, Deserialize)]
struct Selected {
    text: String,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Delete(String),
    Draft,
    Enter,
    Hide,
    Nothing,
}

impl Plugin for Drawer {
    type Act = Act;

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.opened_in = format!("{} {}", cx.now_ms(), cx.local_ms());
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        self.entered = format!("{command} {:?}", cx.value::<Selected>().map(|selected| selected.text));
    }

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        let rows = ["甲", "乙"].map(|name| {
            row_item(name, name).meta(text(format!("{name}的字"))).trail(
                Button::icon_only("x", format!("删掉{name}")).confirm("确定删掉？").on(Act::Delete(name.to_owned())),
            )
        });
        let mut page = column([
            Node::from(input("draft", "草稿").on(Act::Draft).submit(Act::Enter)),
            input("late", "回车才交").send(SendWhen::Enter).on(Act::Draft).into(),
            button("别的").on(Act::Nothing).into(),
            button("收起来").on(Act::Hide).into(),
            List::of("short", rows).into(),
            list("long", 100).into(),
            list("lazy", 3).into(),
            List::of("none", Vec::<Row>::new()).into(),
        ]);
        if !self.gone {
            page = page.push(button("清空").confirm("真的清空？").on(Act::Delete("全部".into())));
        }
        page.into()
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, .. } = request;
        if list != "long" {
            return Vec::new();
        }
        (from..to).map(|at| row_item(at.to_string(), format!("第 {at} 行"))).collect()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Delete(name) => self.deleted.push(name),
            Act::Draft => {
                self.draft = cx.value().unwrap_or_default();
                self.drafts += 1;
            }
            Act::Enter => {
                self.entered = cx.value().unwrap_or_default();
                if let Some(surface) = cx.surface().cloned() {
                    cx.edit(&surface, "draft", Edit::Clear);
                }
            }
            Act::Hide => self.gone = true,
            Act::Nothing => {}
        }
    }
}

fn page() -> Surface {
    Surface::page("main")
}

fn started() -> Fake<Drawer> {
    Fake::<Drawer>::new().start()
}

#[test]
fn a_button_that_asks_runs_on_the_second_click() {
    let mut fake = started();
    fake.click(&page(), "删掉甲");
    assert!(fake.plugin().deleted.is_empty());
    assert_eq!(fake.asking(&page()), ["确定删掉？"]);
    assert!(fake.texts(&page()).contains(&"确定删掉？".to_owned()));
    fake.click(&page(), "确定删掉？");
    assert_eq!(fake.plugin().deleted, ["甲"]);
    assert!(fake.asking(&page()).is_empty());
    fake.click(&page(), "清空");
    fake.click(&page(), "清空");
    assert_eq!(fake.plugin().deleted, ["甲", "全部"]);
}

#[test]
fn not_answering_a_button_that_asks_runs_nothing() {
    let mut fake = started();
    fake.click(&page(), "清空");
    fake.escape();
    assert!(fake.asking(&page()).is_empty());
    fake.click(&page(), "清空");
    fake.pass(4_000);
    assert!(fake.asking(&page()).is_empty());
    fake.click(&page(), "清空");
    fake.hide(&page());
    fake.click(&page(), "清空");
    assert!(fake.plugin().deleted.is_empty());
    fake.click(&page(), "收起来");
    assert!(fake.asking(&page()).is_empty());
}

#[test]
fn another_click_leaves_the_question_open() {
    let mut fake = started();
    fake.click(&page(), "删掉甲");
    fake.click(&page(), "删掉乙");
    fake.click(&page(), "别的");
    fake.escape();
    assert_eq!(fake.asking(&page()), ["确定删掉？", "确定删掉？"]);
    fake.click(&page(), "删掉乙");
    assert_eq!(fake.plugin().deleted, ["乙"]);
}

#[test]
#[should_panic(expected = "没有按钮 确定删掉？")]
fn the_confirm_words_press_nothing_before_the_question() {
    started().click(&page(), "确定删掉？");
}

#[test]
fn rows_are_read_whether_they_are_in_the_tree_or_asked_for() {
    let mut fake = started();
    assert_eq!(fake.row_texts(&page(), "short", 0, 60), ["甲", "甲的字", "乙", "乙的字"]);
    assert_eq!(fake.row_texts(&page(), "short", 1, 2), ["乙", "乙的字"]);
    assert!(fake.row_texts(&page(), "short", 2, 60).is_empty());
    assert_eq!(fake.row_texts(&page(), "long", 98, 160), ["第 98 行", "第 99 行"]);
    assert!(fake.row_texts(&page(), "none", 0, 60).is_empty());
}

#[test]
#[should_panic(expected = "没有列表 shrot")]
fn a_list_that_is_not_there_is_said() {
    started().row_texts(&page(), "shrot", 0, 60);
}

#[test]
#[should_panic(expected = "列表 lazy 报了 3 行")]
fn a_list_whose_rows_never_come_is_said() {
    started().row_texts(&page(), "lazy", 0, 60);
}

#[test]
fn typing_without_enter_goes_to_on() {
    let mut fake = started();
    fake.type_into(&page(), "draft", "半句");
    assert_eq!((fake.plugin().draft.as_str(), fake.plugin().entered.as_str()), ("半句", ""));
    fake.type_into(&page(), "late", "不交");
    assert_eq!(fake.plugin().draft, "半句");
    fake.submit(&page(), "draft", "一句");
    assert_eq!((fake.plugin().entered.as_str(), fake.plugin().drafts), ("一句", 1));
}

#[test]
fn the_time_zone_is_the_tests_own() {
    let at = 1_800_000_000_000;
    assert_eq!(started().plugin().opened_in, format!("{at} {}", at + 8 * 3_600_000));
    let west = Fake::<Drawer>::new().utc_offset(-300).at(at).start();
    assert_eq!(west.plugin().opened_in, format!("{at} {}", at - 5 * 3_600_000));
}

#[test]
fn a_command_reads_the_input_it_was_given() {
    let mut fake = Fake::<Drawer>::new().start();
    fake.command_with("quote", &Selected { text: "一句话".to_owned() });
    assert_eq!(fake.plugin().entered, "quote Some(\"一句话\")");
    fake.command("quote");
    assert_eq!(fake.plugin().entered, "quote None");
}
