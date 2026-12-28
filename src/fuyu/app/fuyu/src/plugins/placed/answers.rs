use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering, time::Duration};

use app_kernel::Patience;
use app_shell_ui::{CardKeyTarget, Deed, Host, Island, PageEntry, Room};
use fuyu_api::{Closed, DeliveryState, Inbound, Outbound, Point, Surface, raw};
use fuyu_view::{Action, Banner, Broken, Button, Hover, Level, button, text};
use gpui::{AnyElement, App, Pixels, Size, TestAppContext, VisualTestContext, Window, px, size};
use serde_json::{Value, json};

use super::{At, Bridge, convert, decode};
use crate::offer::fake;

const RUST: &str = "@one/review";
const NODE: &str = "@two/review";
const KEY: &str = "Ctrl+Alt+Y";
const SEAL: &str = "草稿:一\r\n二\n";
const ANSWER: &str = " \n{\n  \"id\": 7, \"text\": \"引号\\\"和换行\\n\"\n}\t";

#[test]
fn only_enabled_request_buttons_need_json_even_when_the_first_slot_is_a_placeholder() {
    let body = Banner::new().with_level(Level::Urgent).with_content(Some(Box::new(text("Review").into())));
    let node = json!({"title":"","level":"urgent","content":{"text":{"spans":[{"text":"Review"}]}}});
    let mut later = button("稍后");
    later.on = Action::new("not ready".into());
    let busy = body.clone().with_buttons(vec![later.clone().busy(true), later.clone().disabled(true)]);
    let waiting = json!({"title":"","level":"urgent","content":node["content"],"buttons":[
        {"label":"稍后","busy":true,"on":"not ready"},{"label":"稍后","disabled":true,"on":"not ready"}
    ]});
    let ordinary = Banner::new().with_buttons(vec![later]);
    let plain = json!({"title":"","buttons":[{"label":"稍后","on":"not ready"}]});
    for (card, payload) in [(body, node), (ordinary, plain), (busy.clone(), waiting.clone())] {
        for bytes in [serde_json::to_vec(&card).unwrap(), serde_json::to_vec(&payload).unwrap()] {
            assert_eq!(decode::<Banner>(&bytes).unwrap(), card);
        }
    }
    let mut enabled = busy;
    enabled.buttons[1].disabled = false;
    let mut node = waiting;
    node["buttons"][1]["disabled"] = json!(false);
    for payload in [json!(enabled), node] {
        let error = decode::<Banner>(&serde_json::to_vec(&payload).unwrap()).unwrap_err();
        assert_eq!(error, "审批横幅的第 2 个按钮的动作不是完整的 JSON 值");
    }
}

#[test]
fn an_unnamed_button_keeps_its_own_diagnostic_before_any_action_is_checked() {
    let mut first = button("批准").seals(SEAL);
    first.on = Action::new("not ready".into());
    let rust = Banner::new().with_buttons(vec![first, button("").on(false)]);
    let node = json!({"title":"","buttons":[
        {"label":"批准","seal":SEAL,"on":"not ready"},{"label":"","on":"false"}
    ]});
    for card in [json!(rust), node] {
        let error = decode::<Banner>(&serde_json::to_vec(&card).unwrap()).unwrap_err();
        assert_eq!(error, Broken::Unnamed("按钮").to_string());
    }
}

#[test]
fn plain_actions_stay_unsealed_even_if_they_look_like_a_packed_button() {
    let assets = convert::Assets { svg: &|_| None, picture: &|_| None };
    let arrival = convert::Arrival { by_user: false, at: 0.0 };
    let sealed = button("批准").on(true).seals(SEAL);
    let hover = Hover::new().with_buttons(vec![sealed]);
    let entry = convert::hover(RUST, "check", &hover, None, assets);
    let encoded = entry.buttons[0].action.clone();
    assert_eq!(convert::unpacked(encoded.clone()), (Action::of(&true), SEAL.to_owned()));
    let mut plain = button("稍后");
    plain.on = Action::new(encoded);
    let card = Banner::new().with_on(plain.on.clone()).with_buttons(vec![plain]);
    let notice = convert::notice(RUST, "check", &card, None, arrival, assets);
    assert!(!notice.banner.is_request());
    for action in [notice.on, notice.banner.buttons[0].action.clone()] {
        assert_eq!(convert::unpacked(action), (card.on.clone(), String::new()));
    }
}

struct Recorder {
    bridge: Rc<Bridge>,
    keys: RefCell<Vec<CardKeyTarget>>,
}

impl Host for Recorder {
    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.bridge.page(page, size, window, cx)
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.bridge.banner(plugin, id, window, cx)
    }

    fn utc_offset_minutes(&self) -> i32 {
        self.bridge.utc_offset_minutes()
    }

    fn banner_seen(&self, visible: Option<(&str, &str)>, cx: &mut App) {
        self.bridge.banner_seen(visible, cx);
    }

    fn card_targets(&self, targets: &[CardKeyTarget], _: bool, _: &mut App) {
        self.keys.replace(targets.to_vec());
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        if matches!(deed, Deed::BannerPressed { .. }) {
            self.bridge.told(deed.clone(), cx);
        }
        self.bridge.told(deed, cx);
    }
}

async fn reviewers() -> fake::World {
    const MANIFEST: &str = r#"
        points = [{ kind = "island.banner/v2", id = "ask", title = { zh = "审批", en = "Review" } }]
        commands = [{ id = "post", title = { zh = "发送", en = "Post" } }]"#;
    let world = fake::World::new();
    world.fakes.script("review", || fake::plain(&[], |message, out| {
        if let Inbound::Command { id, input, .. } = message {
            if let Some(card) = input {
                out.said.push(Outbound::Put { surface: Surface::new(Point::Banner, "ask"), content: raw(card).unwrap() });
            }
            out.done(*id, Value::Null);
        }
        Ok(())
    }));
    world.install(RUST, "review", MANIFEST).await;
    world.fakes.node.store(true, Ordering::SeqCst);
    let folder = world.package(NODE, "1.0.0", "review", &format!("runtime = \"node\"\n{MANIFEST}"));
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(RUST).await;
    world.up(NODE).await;
    world
}

fn request(plugin: &str, on: &str) -> Value {
    if plugin == NODE {
        return json!({"title":"Review","level":"urgent","buttons":[
            {"label":"拒绝","on":"false","shortcut":"Ctrl+Alt+N"},
            {"icon":{"name":"check"},"name":"批准","style":"ghost","on":on,"seal":SEAL,"shortcut":KEY,"confirm":"确认批准？"}
        ]});
    }
    let mut approve = Button::icon_only("check", "批准").seals(SEAL).shortcut(KEY).confirm("确认批准？");
    approve.on = Action::new(on.into());
    json!(Banner::new().with_title("Review".into()).with_level(Level::Urgent)
        .with_buttons(vec![button("拒绝").on(false).shortcut("Ctrl+Alt+N"), approve]))
}

fn advance(cx: &mut VisualTestContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn only_the_corrected_answer_reaches_each_plugin_once_even_on_duplicate_press(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(reviewers());
    let (bridge, _) = Bridge::new(true);
    bridge.kernel.replace(Some(world.kernel.clone()));
    let recorder = Rc::new(Recorder { bridge: bridge.clone(), keys: RefCell::default() });
    let host = recorder.clone();
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let (island, cx) = cx.add_window_view(move |_, _| {
        Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    let hit = |cx: &mut VisualTestContext, key: &CardKeyTarget| {
        cx.update(|window, cx| island.update(cx, |island, cx| {
            island.press_card_hit(key, cx.background_executor().now(), window, cx)
        }))
    };
    for plugin in [RUST, NODE] {
        let at = At::new(plugin, Point::Banner, "ask");
        let post = |cx: &mut VisualTestContext, on: &str| {
            runtime.block_on(world.kernel.command(plugin, "post", Some(request(plugin, on)))).unwrap();
            cx.update(|window, cx| island.update(cx, |island, cx| bridge.placed(&at, island, window, cx)));
            cx.run_until_parked();
            cx.update(|_, cx| island.read(cx).desk().banners().shown().cloned().unwrap())
        };
        let first = post(cx, "true");
        advance(cx, 1_000);
        let old = recorder.keys.borrow()[1].clone();
        let failed = post(cx, "true false");
        assert!(failed.buttons.is_empty() && failed.has_view && recorder.keys.borrow().is_empty());
        assert!(!hit(cx, &old));
        assert!(!world.kernel.take_banner_action(plugin, "ask", failed.revision));
        cx.update(|window, cx| island.update(cx, |island, cx| bridge.retry_view(at.clone(), island, window, cx)));
        cx.run_until_parked();
        assert!(recorder.keys.borrow().is_empty());
        let fixed = post(cx, ANSWER);
        assert!(first.revision < failed.revision && failed.revision < fixed.revision);
        for stale in [first.revision, failed.revision] {
            assert!(!world.kernel.take_banner_action(plugin, "ask", stale));
        }
        let approve = &fixed.buttons[1];
        assert_eq!((approve.label.as_str(), approve.delay_ms, approve.confirm.as_str()), ("批准", 500, "确认批准？"));
        assert_eq!(convert::unpacked(approve.action.clone()), (Action::new(ANSWER.into()), SEAL.to_owned()));
        let current = recorder.keys.borrow()[1].clone();
        assert_eq!(current.key(), KEY);
        advance(cx, 100);
        assert!(!hit(cx, &current));
        advance(cx, 600);
        assert!(!hit(cx, &old));
        assert!(hit(cx, &current));
        assert_eq!(world.kernel.banner_revision(plugin, "ask"), Some(fixed.revision));
        advance(cx, 300);
        assert!(hit(cx, &current));
        assert!(!hit(cx, &current));
        runtime.block_on(world.kernel.command(plugin, "post", None)).unwrap();
        let mut deliveries = Vec::new();
        let mut answers = Vec::new();
        let mut closed = Vec::new();
        for (owner, message) in fake::lock(&world.fakes.heard).iter() {
            if owner.as_ref() != plugin {
                continue;
            }
            match serde_json::from_str::<Inbound>(message).unwrap() {
                Inbound::Delivery { revision, state, .. } => deliveries.push((revision, state)),
                Inbound::Act { surface, act, .. } => answers.push((surface, act.action)),
                Inbound::Closed { why, .. } => closed.push(why),
                _ => {}
            }
        }
        assert_eq!(deliveries, [
            (first.revision, DeliveryState::Shown),
            (failed.revision, DeliveryState::Unavailable),
            (fixed.revision, DeliveryState::Shown),
        ]);
        assert_eq!(answers, [(at.surface, Action::new(ANSWER.into()))]);
        assert_eq!(answers[0].1.read::<Value>(), Some(json!({"id":7,"text":"引号\"和换行\n"})));
        assert_eq!(closed, [Closed::Acted]);
    }
    runtime.block_on(world.kernel.close());
}
