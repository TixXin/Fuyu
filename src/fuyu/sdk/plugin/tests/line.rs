use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Hover, Line, Playhead, Span, Sung, TimedFill, Trail, text, timed_line};
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Sings;

fn sung(words: &str) -> Line {
    Line { spans: vec![Span::new(words)], ..Line::default() }
}

fn song() -> Hover {
    Hover { title: "song".into(), body: "singer".into(), cover: "assets/cover.png".into(), ..Hover::default() }
}

fn singing() -> Trail {
    let line = timed_line(1_000, "la la").until(3_000);
    let sung = Sung { line, playhead: Playhead::Walking { millis: 1_200, at: 5, rate: 1.5 }, fill: TimedFill::Words, look: Default::default() };
    Trail { text: "la la".into(), name: "lyrics".into(), sung: Some(sung), ..Trail::default() }
}

impl Plugin for Sings {
    type Act = ();

    fn start(&mut self, cx: &mut Cx<()>) {
        cx.put_line("lyric", &sung("first"));
        cx.hover("now", &song());
        cx.trail("bar", &singing());
    }

    fn command(&mut self, command: &str, cx: &mut Cx<()>) {
        match command {
            "next" => cx.put_line("lyric", &sung("second")),
            _ => {
                cx.remove_line("lyric");
                cx.hide_hover("now");
            }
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

#[test]
fn a_card_and_a_sung_line_arrive_as_they_were_put() {
    let mut fake = Fake::<Sings>::new().start();
    assert_eq!(fake.hover("now"), Some(song()));
    assert_eq!(fake.trail("bar"), Some(singing()));
    fake.command("hush");
    assert_eq!(fake.hover("now"), None);
}
