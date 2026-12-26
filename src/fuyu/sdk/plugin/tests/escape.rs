use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{button, column, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface};
use fuyu_plugin::api::Point;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Answers {
    shown: Vec<String>,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Answer,
    Clear,
}

impl Plugin for Answers {
    type Act = Act;

    fn view(&self, _: &Surface, _: &Env) -> Node {
        let page = column([Node::from(button("ask").on(Act::Answer)), button("clear").confirm("sure?").on(Act::Clear).into()]);
        if self.shown.is_empty() { page.into() } else { page.push(text(self.shown.join(" "))).on_escape(Act::Clear).into() }
    }

    fn act(&mut self, act: Act, _: &mut Cx<Act>) {
        match act {
            Act::Answer => self.shown.push("answer".into()),
            Act::Clear => self.shown.clear(),
        }
    }
}

fn page() -> Surface {
    Surface::new(Point::IslandPage, "main")
}

#[test]
fn escape_takes_the_answer_away_and_then_nobody_wants_it() {
    let mut fake = Fake::<Answers>::new().start();
    assert!(!fake.escape_page(&page()));
    fake.click(&page(), "ask");
    assert!(fake.escape_page(&page()));
    assert!(fake.plugin().shown.is_empty());
    assert!(!fake.escape_page(&page()));
}

#[test]
fn a_button_that_asks_takes_the_key_before_the_page_does() {
    let mut fake = Fake::<Answers>::new().start();
    fake.click(&page(), "ask");
    fake.click(&page(), "clear");
    assert!(fake.escape_page(&page()));
    assert!(fake.asking(&page()).is_empty());
    assert_eq!(fake.plugin().shown, ["answer"]);
    assert!(fake.escape_page(&page()));
    assert!(fake.plugin().shown.is_empty());
}
