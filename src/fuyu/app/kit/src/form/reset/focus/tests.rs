use gpui::{
    AppContext, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, Role,
    TestAppContext, VisualTestContext, point, px,
};

use crate::{
    Tone,
    form::{Control, Field, Form, FormAction, FormEvent, FormReset, FormSpec, RecordEdit, Section, Value},
    testing::{Log, Seen, show},
};

#[derive(Clone, Debug, PartialEq)]
enum Sent {
    Edit(FormEvent),
    Reset(FormReset),
    Table(String),
}

fn rows(fields: Vec<Field>) -> FormSpec {
    FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }
}

fn bell(key: &'static str) -> Field {
    Field::new(key, "铃铛", Control::Toggle(true)).default(Value::Flag(false))
}

fn shown(cx: &mut TestAppContext, spec: FormSpec) -> (Entity<Form>, Log<Sent>, &mut VisualTestContext) {
    let log = Log::default();
    let form = cx.update(|cx| {
        let form = cx.new(|cx| Form::new(spec, cx));
        let edits = log.clone();
        cx.subscribe(&form, move |_, event: &FormEvent, _| edits.add(Sent::Edit(event.clone()))).detach();
        let resets = log.clone();
        cx.subscribe(&form, move |_, event: &FormReset, _| resets.add(Sent::Reset(event.clone()))).detach();
        let tables = log.clone();
        cx.subscribe(&form, move |_, event: &FormAction, _| {
            if let FormAction::Record { key, edit: RecordEdit::Reset } = event {
                tables.add(Sent::Table(key.to_string()));
            }
        }).detach();
        form
    });
    let drawing = form.clone();
    (form, log, show(cx, move |_, _| drawing.clone()))
}

fn focused(cx: &mut VisualTestContext) -> (Role, String) {
    cx.redraw();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, node) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
        (node.role(), node.label().unwrap_or_default().to_owned())
    })
}

fn down(cx: &mut VisualTestContext, key: &'static str, is_held: bool) {
    cx.simulate_event(KeyDownEvent { keystroke: Keystroke::parse(key).unwrap(), is_held, prefer_character_input: false });
    cx.run_until_parked();
}

fn up(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
    cx.run_until_parked();
}

#[gpui::test]
fn a_failure_inserted_above_the_arrow_keeps_its_tab_position_and_full_key(cx: &mut TestAppContext) {
    let (form, log, cx) = shown(cx, rows(vec![bell("rust bell"), bell("node bell")]));
    cx.keys("tab tab tab");
    assert_eq!(focused(cx), (Role::Button, "恢复默认 铃铛".into()));
    let mut other = bell("node bell").help("点铃铛暂停");
    other.title = "Bell".into();
    let mut next = rows(vec![bell("rust bell"), other]);
    next.sections.insert(0, Section {
        fields: vec![Field::new("failure", "保存失败", Control::Note(Tone::Danger))],
        ..Section::default()
    });
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(next, window, cx)));
    assert_eq!(focused(cx), (Role::Button, "恢复默认 Bell".into()));
    assert!(cx.need(Role::Button, "恢复默认 Bell").description().is_some());
    cx.keys("tab");
    assert_eq!(focused(cx), (Role::Switch, "Bell".into()));
    cx.keys("shift-tab");
    assert_eq!(focused(cx), (Role::Button, "恢复默认 Bell".into()));
    assert!(log.take().is_empty());
    cx.keys("enter");
    assert_eq!(log.take(), [Sent::Edit(FormEvent::Change { key: "node bell".into(), value: Value::Flag(false) })]);
}

#[gpui::test]
fn a_held_key_cannot_restart_after_a_refresh_or_a_change_of_reset_route(cx: &mut TestAppContext) {
    let (form, log, cx) = shown(cx, rows(vec![bell("bell")]));
    cx.keys("tab");
    down(cx, "enter", false);
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(rows(vec![bell("bell")]), window, cx)));
    assert_eq!(focused(cx), (Role::Button, "恢复默认 铃铛".into()));
    down(cx, "enter", true);
    up(cx, "enter");
    assert!(log.take().is_empty());
    down(cx, "space", false);
    cx.update(|_, cx| form.update(cx, |form, cx| form.set_reset_keys([("bell".into(), true)], cx)));
    cx.redraw();
    down(cx, "space", true);
    up(cx, "space");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn equal_overrides_and_records_only_emit_their_own_reset_once(cx: &mut TestAppContext) {
    let table = Control::Records { rows: vec![], min: 0, max: 4, sortable: false, changed: true };
    let (form, log, cx) = shown(cx, rows(vec![bell("bell").default(Value::Flag(true)), Field::new("table", "列表", table)]));
    cx.update(|_, cx| form.update(cx, |form, cx| form.set_reset_keys([("bell".into(), true)], cx)));
    cx.redraw();
    cx.keys("tab");
    down(cx, "space", false);
    down(cx, "space", true);
    assert!(log.take().is_empty());
    up(cx, "space");
    assert_eq!(log.take(), [Sent::Reset(FormReset { key: "bell".into() })]);
    cx.keys("tab");
    assert_eq!(focused(cx), (Role::Button, "恢复默认 列表".into()));
    down(cx, "enter", false);
    down(cx, "enter", true);
    up(cx, "enter");
    assert_eq!(log.take(), [Sent::Table("table".into())]);
}

#[gpui::test]
fn releasing_over_a_replacement_default_does_not_apply_it(cx: &mut TestAppContext) {
    let row = |default: &'static str| Field::new("note", "备注", Control::Text {
        value: "内容".into(), placeholder: "".into(),
    }).default(Value::Text(default.into()));
    let (form, log, cx) = shown(cx, rows(vec![row("甲")]));
    let bounds = cx.need(Role::Button, "恢复默认 备注").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let position = point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32));
    cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(rows(vec![row("乙")]), window, cx)));
    cx.redraw();
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert!(log.take().is_empty());
    cx.press(Role::Button, "恢复默认 备注");
    assert_eq!(log.take(), [Sent::Edit(FormEvent::Change { key: "note".into(), value: Value::Text("乙".into()) })]);
}
