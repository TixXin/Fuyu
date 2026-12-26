use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, api::{Inbound, read_batch}, fake::Fake};
use fuyu_plugin::view::{FormEvent, FormValue, text};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Default, Serialize, Deserialize)]
struct Probe(Vec<String>);

impl Plugin for Probe {
    type Act = ();

    fn view(&self, _: &Surface, _: &Env) -> Node { text("").into() }

    fn act(&mut self, _: (), cx: &mut Cx<()>) {
        let event = cx.form_event::<bool>().unwrap().unwrap();
        self.0.push(format!("{} {:?}", event.key, event.value));
    }

    fn command(&mut self, _: &str, cx: &mut Cx<()>) {
        self.0.push(match cx.try_value::<Option<bool>>() {
            Ok(None) => "missing",
            Ok(Some(None)) => "null",
            Ok(Some(Some(false))) => "false",
            Ok(Some(Some(true))) => "true",
            Err(_) => "invalid",
        }.into());
    }
}

#[test]
fn input_keeps_null_distinct_from_omission_and_type_errors() {
    let mut fake = Fake::<Probe>::new().start();
    fake.command("go");
    fake.command_with("go", &json!(null));
    fake.command_with("go", &false);
    fake.command_with("go", &42);
    assert_eq!(fake.plugin().0, ["missing", "null", "false", "invalid"]);
}

#[test]
fn button_null_survives_the_message_and_the_list_envelope() {
    let bytes = br#"[{"act":{"surface":{"point":"settings.page/v2","id":"a"},"act":{"action":"null","row":"go","value":null}}}]"#;
    let Ok(Inbound::Act { act, .. }) = read_batch(bytes).remove(0) else { panic!("act") };
    let event = FormEvent::<bool>::read("go", false, act.value.as_ref()).unwrap();
    assert_eq!(event.value, FormValue::Null);
    let nested = json!({"field":"go","value":null});
    let event = FormEvent::<bool>::read("outer", true, Some(&nested)).unwrap();
    assert_eq!((event.key, event.row, event.value), ("go", Some("outer"), FormValue::Null));
    assert_eq!(FormEvent::<bool>::read("go", false, None).unwrap().value, FormValue::Missing);
    assert!(FormEvent::<bool>::read("go", false, Some(&json!(42))).is_err());
}

#[test]
fn old_hosts_get_the_fallback_and_row_context_preserves_the_range() {
    let env = Env::default();
    let surface = Surface::page("test");
    let request = fuyu_plugin::RowsRequest::new(&surface, "items", 2..7, &env);
    assert_eq!(request.range(), 2..7);
    assert_eq!(request.list, "items");
    let fallback = env.node_or(text("rich"), || text("simple").into());
    assert_eq!(fallback, Node::from(text("simple")));
    assert!(fuyu_plugin::api::Start::new(1).view_nodes.iter().any(|kind| kind == "text"));
}

#[test]
fn form_callbacks_receive_the_key_and_a_typed_value() {
    use fuyu_plugin::{api::UserAct, view::Action};
    let mut fake = Fake::<Probe>::new().start();
    let action = || UserAct::new(Action::of(&())).with_row(Some("run".into()));
    let page = Surface::page("page");
    fake.act(&page, action().with_value(Some(json!(null))));
    fake.act(&page, action().with_value(Some(json!(false))));
    assert_eq!(fake.plugin().0, ["run Null", "run Value(false)"]);
}
