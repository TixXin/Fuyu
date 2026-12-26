use fuyu_plugin::api::{Inbound, Outbound, Start, UserAct, ViewFrame, WidgetContext};
use fuyu_plugin::view::{Action, text};
use fuyu_plugin::{Cx, Env, Frame, Node, Plugin, Point, Runtime, Surface};
use serde::{Deserialize, Serialize};
use serde_json::json;

const A: &str = "desktop/1";
const B: &str = "desktop/2";
const HOME: &str = "1";

fn meter() -> Surface {
    Surface::new(Point::Widget, "meter")
}

fn card(instance: &str) -> Surface {
    meter().with_instance(Some(instance.to_owned()))
}

fn page() -> Surface {
    Surface::page("meter")
}

#[derive(Default, Serialize, Deserialize)]
struct Meters {
    total: u64,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Draw(Surface),
    Pair,
    Rows,
    LegacyRows,
    Mixed,
    Defer,
    Later,
    Shared,
    Write,
    LegacyWrite,
    WrongCard,
}

impl Plugin for Meters {
    type Act = Act;

    fn view(&self, _: &Surface, _: &Env) -> Node {
        text(self.total.to_string()).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Draw(target) => cx.redraw(&target),
            Act::Pair => {
                cx.redraw(&meter());
                cx.redraw(&card(B));
                cx.redraw(&meter());
            }
            Act::Rows => cx.only_rows_changed(&meter(), "samples"),
            Act::LegacyRows => cx.rows_changed(&meter(), "samples"),
            Act::Mixed => {
                cx.only_rows_changed(&card(B), "totals");
                cx.redraw(&meter());
                cx.only_rows_changed(&card(B), "samples");
            }
            Act::Defer => {
                let saved = cx.surface().unwrap().clone();
                cx.only_rows_changed(&meter(), "samples");
                cx.post(Act::Later);
                cx.run(async move { saved }, Act::Draw);
            }
            Act::Later => {
                assert!(cx.surface().is_none());
                assert!(cx.widget_instance().is_none());
                assert!(cx.frame().widget.is_none());
                cx.rows_changed(&meter(), "totals");
                cx.redraw(&meter());
                cx.only_rows_changed(&meter(), "samples");
            }
            Act::Shared => self.total += 1,
            Act::Write | Act::LegacyWrite => {
                let Some(widget) = cx.frame().widget else { return cx.redraw(&meter()) };
                let ml = widget.config["ml"].as_f64().unwrap();
                let patch = [("ml".to_owned(), json!(ml + 100.0))].into();
                if matches!(act, Act::LegacyWrite) {
                    cx.update_widget(&widget.instance, widget.revision, patch);
                } else {
                    cx.only_update_widget(&widget.instance, widget.revision, patch);
                }
            }
            Act::WrongCard => cx.only_update_widget(B, 1, [("ml".to_owned(), json!(0))].into()),
        }
    }
}

fn show(instance: &str, visible: bool) -> Inbound {
    Inbound::Visible { surface: card(instance), visible }
}

fn render(id: u64, instance: &str, ml: u32, revision: u64) -> Inbound {
    let widget = WidgetContext {
        instance: instance.to_owned(),
        place: if instance == HOME { "home" } else { "desktop" }.to_owned(),
        size: "m".into(),
        config: [("ml".into(), json!(f64::from(ml)))].into(),
        revision,
    };
    let frame = ViewFrame { area: Frame::new(224, 98, false), widget: Some(Box::new(widget)) };
    Inbound::RenderWidget { id, surface: card(instance), frame }
}

fn click(surface: Surface, action: Act) -> Inbound {
    Inbound::Act { surface, act: UserAct::new(Action::of(&action)), seq: 0 }
}

fn start() -> Runtime<Meters> {
    let mut app = Runtime::default();
    app.turn(vec![
        Ok(Inbound::Start(Box::new(Start::new(1)))),
        Ok(show(A, true)),
        Ok(show(B, true)),
        Ok(show(HOME, true)),
        Ok(Inbound::Visible { surface: page(), visible: true }),
    ]);
    app
}

fn changes(out: &[Outbound], expected: &[(Surface, Option<&str>)]) {
    let actual: Vec<_> = out.iter().filter_map(|message| match message {
        Outbound::Changed { surface, list } => Some((surface, list.as_deref())),
        _ => None,
    }).collect();
    assert_eq!(actual.len(), expected.len(), "{out:?}");
    for (surface, list) in expected {
        assert!(actual.contains(&(surface, *list)), "{out:?} 里缺少 {surface:?} {list:?}");
    }
}

fn update(message: &Outbound, card: &str, revision: u64, ml: u32) {
    let Outbound::WidgetUpdate { instance, expected_revision, patch } = message else { panic!("{message:?}") };
    assert_eq!(instance, card);
    assert_eq!(*expected_revision, revision);
    assert_eq!(patch.len(), 1);
    assert_eq!(patch["ml"], json!(f64::from(ml)));
}

#[test]
fn only_the_same_declaration_can_borrow_the_current_instance() {
    let mut app = start();
    for instance in [A, B, HOME] {
        let out = app.turn(vec![Ok(click(card(instance), Act::Draw(meter())))]);
        assert_eq!(out.len(), 1);
        changes(&out, &[(card(instance), None)]);
    }
    let out = app.turn(vec![Ok(click(card(A), Act::Draw(page())))]);
    changes(&out, &[(page(), None)]);
    let out = app.turn(vec![
        Ok(click(page(), Act::Draw(meter()))),
        Ok(click(card(A), Act::Draw(Surface::new(Point::Widget, "other")))),
    ]);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn a_full_refresh_covers_only_its_own_lists_in_either_order() {
    let mut app = start();
    let out = app.turn(vec![
        Ok(click(card(A), Act::Rows)),
        Ok(click(card(A), Act::Mixed)),
        Ok(click(card(A), Act::Rows)),
        Ok(click(card(B), Act::Rows)),
    ]);
    changes(&out, &[(card(A), None), (card(B), Some("samples")), (card(B), Some("totals"))]);
    let out = app.turn(vec![Ok(click(card(A), Act::Pair))]);
    changes(&out, &[(card(A), None), (card(B), None)]);
}

#[test]
fn delayed_actions_need_an_explicit_card_even_when_only_home_is_left() {
    let mut app = start();
    app.turn(vec![Ok(render(2, A, 100, 1))]);
    let out = app.turn(vec![Ok(click(card(A), Act::Defer)), Ok(show(A, false)), Ok(show(B, false))]);
    changes(&out, &[(card(A), None)]);
    let out = app.turn(vec![Ok(click(page(), Act::Shared))]);
    changes(&out, &[(card(HOME), None), (page(), None)]);
}

#[test]
fn reopening_waits_for_a_fresh_frame_and_preserves_the_other_card() {
    let mut app = start();
    app.turn(vec![Ok(render(2, A, 100, 1)), Ok(render(3, B, 200, 2))]);
    let out = app.turn(vec![Ok(show(A, false)), Ok(show(A, true)), Ok(click(card(A), Act::Write))]);
    changes(&out, &[(card(A), None)]);
    assert_eq!(out.len(), 1);
    let out = app.turn(vec![Ok(click(card(B), Act::Write))]);
    assert_eq!(out.len(), 1);
    update(&out[0], B, 2, 300);
    app.turn(vec![Ok(render(4, A, 500, 5))]);
    let out = app.turn(vec![Ok(click(card(A), Act::Write))]);
    assert_eq!(out.len(), 1);
    update(&out[0], A, 5, 600);
}

#[test]
fn repeated_writes_keep_the_hosts_revision_and_redraw_is_not_a_receipt() {
    let mut app = start();
    let revision = 9_007_199_254_740_993;
    app.turn(vec![Ok(render(2, A, 100, revision))]);
    let out = app.turn(vec![
        Ok(click(card(A), Act::Write)),
        Ok(click(card(A), Act::Write)),
        Ok(click(card(A), Act::Draw(meter()))),
    ]);
    assert_eq!(out.len(), 3);
    update(&out[0], A, revision, 200);
    update(&out[1], A, revision, 200);
    changes(&out, &[(card(A), None)]);
    let out = app.turn(vec![Ok(click(card(A), Act::WrongCard))]);
    assert!(out.is_empty(), "{out:?}");
    let out = app.turn(vec![Ok(click(card(A), Act::Write))]);
    assert_eq!(out.len(), 1);
    update(&out[0], A, revision, 200);
}

#[test]
fn shared_actions_and_legacy_calls_still_refresh_every_visible_surface() {
    let mut app = start();
    let all = [(card(A), None), (card(B), None), (card(HOME), None), (page(), None)];
    app.turn(vec![Ok(render(2, A, 100, 4))]);
    let out = app.turn(vec![
        Ok(click(card(A), Act::Write)),
        Ok(click(card(A), Act::Draw(meter()))),
        Ok(click(card(B), Act::Shared)),
    ]);
    update(&out[0], A, 4, 200);
    changes(&out, &all);
    assert_eq!(app.plugin().total, 1);
    let out = app.turn(vec![Ok(click(card(A), Act::LegacyWrite))]);
    update(&out[0], A, 4, 200);
    changes(&out, &all);
    let out = app.turn(vec![Ok(click(card(A), Act::LegacyRows))]);
    changes(&out, &all);
}
