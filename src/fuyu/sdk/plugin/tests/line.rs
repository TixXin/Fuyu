use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Line, Span, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Sings;

fn sung(words: &str) -> Line {
    Line { spans: vec![Span::new(words)], ..Line::default() }
}

impl Plugin for Sings {
    type Act = ();

    fn start(&mut self, cx: &mut Cx<()>) {
        cx.put_line("lyric", &sung("first"));
    }

    fn command(&mut self, command: &str, cx: &mut Cx<()>) {
        match command {
            "next" => cx.put_line("lyric", &sung("second")),
            _ => cx.remove_line("lyric"),
        }
    }

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        text("").into()
    }

    fn act(&mut self, (): (), _cx: &mut Cx<()>) {}
}

#[test]
fn a_line_under_the_island_is_put_changed_and_removed() {
    let mut fake = Fake::<Sings>::new().start();
    assert_eq!(fake.line("lyric"), Some(sung("first")));
    assert!(fake.trail("lyric").is_none());
    fake.command("next");
    assert_eq!(fake.line("lyric"), Some(sung("second")));
    fake.command("hush");
    assert!(fake.line("lyric").is_none());
}
