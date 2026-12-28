use super::*;

fn declared(id: &str) -> Quick {
    Quick { id: id.into(), action: WingAction::new("Drink", "droplet", "drink"), tells: false }
}

#[test]
fn an_untouched_manifest_button_still_runs_without_input() {
    let [only] = quick(vec![declared("drink")], Vec::new()).try_into().unwrap();
    let press = Press { plugin: "a".into(), command: "drink".into(), id: only.id, tells: only.tells };
    assert_eq!(press.input(WingEdge::Left), None);
}

#[test]
fn a_put_changes_hides_and_adds_buttons() {
    let over = WingAction::default().with_icon("pause".into());
    let added = WingAction::new("Script", "", "run");
    let shown = quick(vec![declared("drink"), declared("gone")], vec![
        ("z".into(), added.clone()),
        ("drink".into(), over),
        ("gone".into(), WingAction::default().with_hidden(true)),
    ]);
    assert_eq!(shown.iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["drink", "z"]);
    assert_eq!((shown[0].action.name.as_str(), shown[0].action.icon.as_str()), ("Drink", "pause"));
    assert_eq!(shown[1].action, added);
    let press = Press { plugin: "a".into(), command: "drink".into(), id: "drink".into(), tells: shown[0].tells };
    assert_eq!(press.input(WingEdge::Right), Some(json!({ "edge": "right", "id": "drink" })));
}

#[test]
fn a_replaced_button_has_another_key_but_a_recoloured_one_does_not() {
    let before = keyed("a", &declared("drink"));
    let mut recoloured = declared("drink");
    recoloured.action.active = true;
    assert_eq!(keyed("a", &recoloured), before);
    let mut replaced = declared("drink");
    replaced.action.icon = "pause".into();
    assert_ne!(keyed("a", &replaced), before);
}

#[gpui::test]
fn a_press_that_arrives_after_its_button_was_replaced_does_nothing(cx: &mut gpui::TestAppContext) {
    let (bridge, _) = Bridge::new(false);
    let heard: Rc<RefCell<Vec<Option<Value>>>> = Rc::default();
    let hears = Rc::clone(&heard);
    bridge.keeps_wings(|_, _| {}, |_| {}, move |_, _, input, _| hears.borrow_mut().push(input));
    let now = declared("drink");
    let press = Press { plugin: "a".into(), command: "drink".into(), id: "drink".into(), tells: true };
    bridge.wings.pressable.borrow_mut().insert(keyed("a", &now), press);
    let mut before = declared("drink");
    before.action.icon = "pause".into();
    let host = Beside(Rc::downgrade(&bridge));
    cx.update(|cx| {
        host.told(WingEdge::Left, WingDeed::Pressed(keyed("a", &before)), cx);
        host.told(WingEdge::Left, WingDeed::Pressed(keyed("a", &now)), cx);
    });
    assert_eq!(*heard.borrow(), [Some(json!({ "edge": "left", "id": "drink" }))]);
}
