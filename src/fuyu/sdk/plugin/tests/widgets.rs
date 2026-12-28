use fuyu_plugin::api::{Frame, ViewFrame, WidgetContext};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{
    Broken, Control, Field, List, Section, Selection, button, check, code, column, diff, form, image, input, markdown, menu, menu_item, popover, row_item,
    text, textarea, toast, toggle, viewer,
};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Album {
    done: Vec<String>,
    wrap: bool,
    pending: bool,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Say(String),
    Wrap,
    Delete,
    Restore,
    Commit,
}

fn said(word: &str) -> Act {
    Act::Say(word.to_owned())
}

impl Plugin for Album {
    type Act = Act;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        let actions = menu("操作", [menu_item("wrap", "换行").checked(self.wrap).stays().on(Act::Wrap)])
            .group("删除", [menu_item("delete", "全部删掉").danger().on(Act::Delete), menu_item("off", "停用的").disabled(true)])
            .group("", [menu_item("more", "更多").inside("", [menu_item("about", "关于").on(said("about"))])]);
        let rows = ["甲", "乙"].map(|name| {
            row_item(name, name).menu(menu("", [menu_item("pin", "置顶").on(said("pin")), menu_item("rename", "改名").renames()]))
        });
        let mut page = column([
            Node::from(actions),
            image("art/cover.png", "封面").width(80).on(said("cover")).into(),
            popover("详情", button("看详情"), column([Node::from(text("里面的字")), button("里面的按钮").on(said("inside")).into(), toggle("里面的开关", false).into()]))
                .into(),
            List::of("files", rows).selection(Selection::Multi, said("picked")).renames(said("renamed")).peeks(said("peek")).into(),
        ]);
        if self.pending {
            page = page.push(toast("delete-1", "删掉了 1 项").undo(Act::Restore).gone(Act::Commit).seconds(6));
        }
        page.into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let row = cx.row().unwrap_or("-").to_owned();
        let value = cx.value::<serde_json::Value>().map_or_else(|| "-".to_owned(), |value| value.to_string());
        match act {
            Act::Say(word) => self.done.push(format!("{word} {row} {value}")),
            Act::Wrap => self.wrap = cx.value().unwrap_or_default(),
            Act::Delete => self.pending = true,
            Act::Restore => {
                self.pending = false;
                self.done.push(format!("restored {value}"));
            }
            Act::Commit => {
                self.pending = false;
                self.done.push(format!("committed {value}"));
            }
        }
    }
}

fn page() -> Surface {
    Surface::new(Point::IslandPage, "page")
}

#[test]
fn menus_pictures_and_popovers_reach_the_plugin() {
    let mut fake = Fake::<Album>::new().start();
    fake.pick(&page(), "操作", "换行");
    assert!(fake.plugin().wrap);
    fake.pick(&page(), "操作", "换行");
    assert!(!fake.plugin().wrap);
    fake.pick(&page(), "操作", "关于");
    fake.press_image(&page(), "封面");
    fake.click(&page(), "里面的按钮");
    assert_eq!(fake.plugin().done, ["about - -", "cover - -", "inside - -"]);
    assert!(fake.texts(&page()).contains(&"里面的字".to_owned()));
}

#[test]
fn a_row_menu_says_which_rows_and_a_row_can_be_renamed_and_looked_at() {
    let mut fake = Fake::<Album>::new().start();
    fake.pick_row(&page(), "files", &["乙"], "置顶");
    fake.pick_row(&page(), "files", &["甲", "乙"], "置顶");
    fake.rename(&page(), "files", "乙", "丙");
    fake.peek(&page(), "files", "甲", true);
    fake.peek(&page(), "files", "甲", false);
    assert_eq!(fake.plugin().done, ["pin 乙 [\"乙\"]", "pin 甲 [\"甲\",\"乙\"]", "renamed 乙 \"丙\"", "peek 甲 true", "peek 甲 false"]);
}

#[test]
fn a_toast_is_undone_or_goes() {
    let mut fake = Fake::<Album>::new().start();
    assert!(fake.toast(&page(), "delete-1").is_none());
    fake.pick(&page(), "操作", "全部删掉");
    assert!(fake.texts(&page()).contains(&"删掉了 1 项".to_owned()));
    fake.undo(&page(), "delete-1");
    assert!(fake.toast(&page(), "delete-1").is_none());
    fake.pick(&page(), "操作", "全部删掉");
    fake.expire(&page(), "delete-1");
    assert_eq!(fake.plugin().done, ["restored \"delete-1\"", "committed \"delete-1\""]);
}

#[test]
fn what_cannot_be_drawn_is_refused() {
    let twice: Node = menu("m", [menu_item("a", "甲")]).group("", [menu_item("b", "乙").inside("", [menu_item("a", "丙")])]).into();
    assert_eq!(check(&twice), Err(Broken::DuplicateId("a".into())));
    let silent: Node = menu("m", [menu_item("a", "")]).into();
    assert_eq!(check(&silent), Err(Broken::Unnamed("菜单项")));
    let many: Node = menu("m", (0..101).map(|at| menu_item(at.to_string(), "项"))).into();
    assert_eq!(check(&many), Err(Broken::TooManyItems));
    assert_eq!(check(&image("a.png", "").into()), Err(Broken::Unnamed("图片")));
    assert_eq!(check(&popover("", button("开"), text("里")).into()), Err(Broken::Unnamed("弹层")));
    let in_row: Node = List::of("l", [row_item("a", "甲").extra(toast("t", "话"))]).into();
    assert_eq!(check(&in_row), Err(Broken::ToastInRow));
    let again: Node = column([toast("t", "话"), toast("t", "又一句")]).into();
    assert_eq!(check(&again), Err(Broken::DuplicateId("t".into())));
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Notes {
    heard: Vec<String>,
    draft: String,
}

#[derive(Serialize, Deserialize)]
enum Note {
    Draft,
    Send,
    Turned,
    Changed,
    Listening,
}

impl Plugin for Notes {
    type Act = Note;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        let fields = vec![
            Field::new("open", "打开", Control::shortcut(String::new(), String::new())),
            Field::new("about", "简介", Control::long(String::new(), String::new(), 0)),
        ];
        column([
            Node::from(textarea("draft", "草稿").value(self.draft.as_str()).on(Note::Draft).submit(Note::Send)),
            viewer("art/a.png", "原图").on_turn(Note::Turned).into(),
            code("let a = 1;").language("rust").into(),
            markdown("**正文**").into(),
            diff("甲", "乙").name("a.txt").into(),
            form([Section::new(fields)]).on(Note::Changed).listening(Note::Listening).into(),
        ])
        .into()
    }

    fn act(&mut self, act: Note, cx: &mut Cx<Note>) {
        let row = cx.row().unwrap_or("-").to_owned();
        let value = cx.value::<serde_json::Value>().map_or_else(|| "-".to_owned(), |value| value.to_string());
        let word = match act {
            Note::Draft => {
                self.draft = cx.value().unwrap_or_default();
                "draft"
            }
            Note::Send => "send",
            Note::Turned => "turned",
            Note::Changed => "changed",
            Note::Listening => "listening",
        };
        self.heard.push(format!("{word} {row} {value}"));
    }
}

#[test]
fn text_areas_viewers_and_recorded_shortcuts_reach_the_plugin() {
    let mut fake = Fake::<Notes>::new().start();
    fake.type_into(&page(), "draft", "半句");
    fake.submit(&page(), "draft", "整句");
    fake.turn(&page(), "原图", 3);
    fake.listening(&page(), "open", true);
    fake.fill(&page(), "open", "Ctrl+Alt+T");
    fake.fill(&page(), "about", "两行");
    let heard = [r#"draft - "半句""#, r#"send - "整句""#, "turned - 3", "listening open true", r#"changed open "Ctrl+Alt+T""#, r#"changed about "两行""#];
    assert_eq!(fake.plugin().heard, heard);
    let texts = fake.texts(&page());
    for wanted in ["半句", "let a = 1;", "**正文**", "a.txt"] {
        assert!(texts.iter().any(|text| text == wanted), "{wanted}: {texts:?}");
    }
}

#[test]
fn a_text_area_and_an_input_cannot_share_a_key() {
    let tree: Node = column([Node::from(input("same", "甲")), textarea("same", "乙").into()]).into();
    assert_eq!(check(&tree), Err(Broken::DuplicateId("same".into())));
    assert_eq!(check(&textarea("k", "").into()), Err(Broken::Unnamed("输入框")));
    assert_eq!(check(&viewer("a.png", "").into()), Err(Broken::Unnamed("看图框")));
}

#[derive(Default, Serialize, Deserialize)]
struct Card;

impl Plugin for Card {
    type Act = Act;

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let widget = env.frame().widget;
        let city = widget.as_ref().and_then(|widget| widget.config.get("city")).and_then(|city| city.as_str());
        text(city.unwrap_or("-")).into()
    }

    fn act(&mut self, _: Act, _: &mut Cx<Act>) {}
}

#[test]
fn a_settings_surface_with_an_instance_sees_that_cards_config() {
    let mut fake = Fake::<Card>::new().start();
    let surface = Surface::new(Point::Settings, "cups").with_instance(Some("desktop/2".into()));
    let widget = WidgetContext {
        instance: "desktop/2".into(), place: "desktop".into(), size: "s".into(),
        config: [("city".to_owned(), "Lima".into())].into(), revision: 7,
    };
    let frame = ViewFrame { area: Frame::new(388, 488, false), widget: Some(Box::new(widget)) };
    let drawn = serde_json::to_string(&fake.render_with_frame(&surface, frame)).unwrap();
    assert!(drawn.contains("Lima"), "{drawn}");
}
