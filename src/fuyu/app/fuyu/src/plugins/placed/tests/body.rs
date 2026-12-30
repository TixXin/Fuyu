use std::sync::{Arc, Mutex};

use app_kit::list::{ListDone, ListEvent};
use app_render::{Event, Page};
use app_shell_core::arbiter::banner::Closed as CardClosed;
use app_shell_ui::{AnswerCard, AnswerDisplay, AnswerOutcome, AnswerReply, AnswerState};
use fuyu_api::UserAct;
use fuyu_view::{Amount, Banner, Level, List, Node, Selection, button, column, progress, row_item};
use gpui::{Entity, EntityId};

use super::*;

const POINTS: &str = r#"
points = [
    { kind = "island.banner/v2", id = "ask", title = { zh = "审批", en = "Review" } },
    { kind = "island.banner/v2", id = "other", title = { zh = "另一张", en = "Other" } }
]
commands = [{ id = "change", title = { zh = "更改", en = "Change" } }]"#;
const SEAL: &str = "草稿:七\r\n二";
const ACTION: &str = " \n{ \"id\": 7, \"text\": \"原值\" }\t";

fn confirm() -> Event {
    let act = UserAct::new(Action::new(ACTION.into())).with_list(Some("files".into())).with_row(Some("b".into()));
    Event::Press { act, seal: SEAL.into() }
}

fn retry() -> Event {
    Event::Act(UserAct::new(Action::of(&"retry-view")))
}

fn card(name: &str) -> Banner {
    let mut inside = button("正文确认").seals(SEAL);
    inside.on = Action::new(ACTION.into());
    let list = List::of("files", [
        row_item("a", "文件一").on("detail"), row_item("b", "文件二").button(inside),
    ]).name("文件").selection(Selection::Multi, "pick");
    Banner::new().with_title(name.into()).with_level(Level::Urgent).with_content(Some(Box::new(list.into())))
}

fn ordinary(amount: f64) -> Banner {
    let tree = column([
        Node::from(progress("加载", Amount::Value(amount))),
        button("重试").on("retry-view").into(),
    ]);
    Banner::new().with_title("进度".into()).with_content(Some(Box::new(tree.into())))
}

impl Rig {
    fn cards(cx: &mut TestAppContext) -> Self {
        cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
        Self::with_manifest(cx, POINTS)
    }

    fn banner(&self, at: &At, card: Banner, cx: &mut TestAppContext) -> Entity<Page> {
        self.change(&at.plugin, &at.surface, json!(card));
        self.display(at, cx)
    }

    fn display(&self, at: &At, cx: &mut TestAppContext) -> Entity<Page> {
        self.island.update(cx, |island, window, cx| self.bridge.placed(at, island, window, cx)).unwrap();
        cx.run_until_parked();
        let revision = self.world.kernel.banner_revision(&at.plugin, &at.surface.id).unwrap();
        assert_eq!(self.bridge.drawn_revision(at), Some(revision));
        self.bridge.element(at).unwrap()
    }

    fn front(&self, at: &At, cx: &mut TestAppContext) -> u64 {
        assert!(self.bridge.active(at));
        self.island.update(cx, |island, _, _| {
            let shown = island.desk().banners().shown().unwrap();
            assert!(shown.is(&at.plugin, &at.surface.id) && shown.has_view);
            assert_eq!(self.bridge.drawn_revision(at), Some(shown.revision));
            shown.revision
        }).unwrap()
    }

    fn next_body(&self) -> Option<Msg> {
        let mut messages = self.bridge.messages.borrow_mut();
        while let Ok(msg) = messages.as_mut().unwrap().try_recv() {
            match msg {
                Msg::BannerBody(_) => return Some(msg),
                Msg::Told { at, event: Event::Act(_) | Event::Press { .. }, .. } if at.surface.point == Point::Banner => {
                    panic!("正文动作丢失了来源")
                }
                Msg::RetryView(at) if at.surface.point == Point::Banner => panic!("重试丢失了原卡"),
                _ => {}
            }
        }
        None
    }

    fn click(&self, at: &At, source: EntityId, event: Event) -> Msg {
        self.bridge.tell_body(at, source, event);
        self.next_body().expect("当前正文动作应进入界面队列")
    }

    fn deliver_body(&self, msg: Msg, cx: &mut TestAppContext) -> bool {
        let Msg::BannerBody(input) = msg else { unreachable!() };
        self.island.update(cx, |island, window, cx| self.bridge.receive_body(input, island, window, cx)).unwrap()
    }

    fn deliver_event(&self, msg: Msg, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| self.bridge.take(msg, island, window, cx)).unwrap();
    }

    fn author(&self, at: &At, closed: &[Closed]) -> Vec<UserAct> {
        let mut acts = Vec::new();
        let mut closes = Vec::new();
        for event in self.heard(&at.plugin) {
            match event {
                Inbound::Act { surface, act, .. } => {
                    assert_eq!(surface, at.surface);
                    acts.push(act);
                }
                Inbound::Closed { surface, why } if surface == at.surface => closes.push(why),
                _ => {}
            }
        }
        assert_eq!(closes, closed);
        acts
    }

    fn reinstall(&self, plugin: &str) -> Arc<Mutex<Vec<Action>>> {
        let result = Arc::<Mutex<Vec<Action>>>::default();
        let received = result.clone();
        self.world.fakes.script("replacement", move || {
            let mut original = script();
            let received = received.clone();
            Box::new(move |message, out| {
                if let Inbound::Act { act, .. } = message {
                    fake::lock(&received).push(act.action.clone());
                }
                original(message, out)
            })
        });
        let spec = if plugin == NODE { format!("runtime = \"node\"\n{POINTS}") } else { POINTS.into() };
        let folder = self.world.package(plugin, "1.0.0", "replacement", &spec);
        if plugin == NODE {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(self.world.kernel.install(folder, false, Patience::User)).unwrap();
        self.runtime.block_on(self.world.up(plugin));
        result
    }
}

fn detail(page: &Entity<Page>, cx: &mut TestAppContext) {
    let list = cx.read(|cx| page.read(cx).list("files").unwrap());
    cx.update(|cx| list.update(cx, |_, cx| cx.emit(ListEvent::Press { id: "a".into(), at: 0 })));
    cx.run_until_parked();
}

fn picks(page: &Entity<Page>, cx: &mut TestAppContext) {
    let list = cx.read(|cx| page.read(cx).list("files").unwrap());
    cx.update(|cx| list.update(cx, |_, cx| cx.emit(ListDone::Picks(vec!["b".into(), "a".into()]))));
    cx.run_until_parked();
}

#[gpui::test]
fn unread_details_selection_and_sealed_body_do_not_take_the_footer(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let rig = Rig::cards(cx);
        let at = At::new(plugin, Point::Banner, "ask");
        let banner = card("核对").with_buttons(vec![button("接受").on("footer").seals("footer")]);
        let page = rig.banner(&at, banner, cx);
        let revision = rig.front(&at, cx);
        cx.update(|cx| rig.bridge.banner_read(plugin, "ask", false, cx));
        assert!(!rig.bridge.read.borrow().contains(&at));
        detail(&page, cx);
        let first = rig.next_body().unwrap();
        picks(&page, cx);
        let second = rig.next_body().unwrap();
        assert!(rig.author(&at, &[]).is_empty());
        rig.deliver_event(first, cx);
        rig.deliver_event(second, cx);
        cx.update(|cx| rig.bridge.banner_read(plugin, "ask", true, cx));
        assert!(rig.deliver_body(rig.click(&at, page.entity_id(), confirm()), cx));
        let acts = rig.author(&at, &[]);
        assert_eq!(acts.len(), 3);
        assert!(acts.iter().all(|act| act.list.as_deref() == Some("files")));
        assert_eq!(acts[0].action, Action::of(&"detail"));
        assert_eq!(acts[0].row.as_deref(), Some("a"));
        assert_eq!(acts[1].action, Action::of(&"pick"));
        assert_eq!(acts[1].row, None);
        assert_eq!(acts[1].value, Some(json!(["b", "a"])));
        assert_eq!(acts[2].action.0, ACTION);
        assert_eq!(acts[2].row.as_deref(), Some("b"));
        assert_eq!(rig.front(&at, cx), revision);
        assert_eq!(rig.world.kernel.banner_revision(plugin, "ask"), Some(revision));

        let late = rig.click(&at, page.entity_id(), confirm());
        let shown = rig.island.update(cx, |island, _, _| island.desk().banners().shown().unwrap().clone()).unwrap();
        let card = AnswerCard::new(&*rig.bridge, &shown).unwrap();
        let request = AnswerState::new(card).begin(&shown, 1, &AnswerDisplay::new(), 0, &shown.buttons[0].action).unwrap();
        let reply = cx.update(|cx| rig.bridge.submit_answer(&request, cx));
        assert!(matches!(&reply, AnswerReply::Pending(_)));
        assert!(!rig.deliver_body(late, cx));
        let acts = rig.author(&at, &[]);
        assert_eq!(acts.len(), 4);
        assert_eq!(acts[3].action, Action::of(&"footer"));
        let receipt = cx.update(|cx| rig.bridge.answer_status(&request, cx));
        assert_eq!(receipt.outcome(), AnswerOutcome::Queued);
        cx.update(|cx| rig.bridge.request_closed(request.card(), CardClosed::Acted, cx));
        assert_eq!(rig.world.kernel.banner_revision(plugin, "ask"), None);
        assert!(rig.bridge.element(&at).is_none());
        assert_eq!(rig.author(&at, &[Closed::Acted]).len(), 4);
        drop(reply);
        rig.finish(cx);
    }
}

#[gpui::test]
fn the_old_entity_cannot_follow_a_replacement_before_during_or_after_decode(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        for withdraw in [false, true] {
            let rig = Rig::cards(cx);
            let at = At::new(plugin, Point::Banner, "ask");
            let old = rig.banner(&at, card("第一版"), cx);
            let revision = rig.front(&at, cx);
            detail(&old, cx);
            let queued = rig.next_body().unwrap();
            let pending = rig.click(&at, old.entity_id(), confirm());
            let late = rig.click(&at, old.entity_id(), confirm());
            if withdraw {
                rig.change(plugin, &at.surface, Value::Null);
                assert!(rig.world.kernel.banner_revision(plugin, "ask").is_none());
            }
            let next = if withdraw { "第一版" } else { "第二版" };
            rig.change(plugin, &at.surface, json!(card(next)));
            let current = rig.world.kernel.banner_revision(plugin, "ask").unwrap();
            assert_ne!(revision, current);
            assert_eq!(rig.front(&at, cx), revision);
            assert!(!rig.deliver_body(queued, cx));
            picks(&old, cx);
            rig.deliver_event(rig.next_body().unwrap(), cx);
            let Msg::BannerBody(pending) = pending else { unreachable!() };
            rig.island.update(cx, |island, window, cx| {
                rig.bridge.placed(&at, island, window, cx);
                assert_eq!(rig.bridge.pending_banners.borrow().get(&at), Some(&current));
                assert_eq!(rig.bridge.element(&at).unwrap().entity_id(), old.entity_id());
                assert!(!rig.bridge.receive_body(pending, island, window, cx));
                rig.bridge.tell_body(&at, old.entity_id(), confirm());
                assert!(rig.next_body().is_none());
            }).unwrap();
            cx.run_until_parked();
            let new = rig.bridge.element(&at).unwrap();
            assert_ne!(old.entity_id(), new.entity_id());
            assert_eq!(rig.front(&at, cx), current);
            assert!(!rig.deliver_body(late, cx));
            detail(&old, cx);
            assert!(rig.next_body().is_none());
            let closed = if withdraw { &[Closed::Withdrawn][..] } else { &[] };
            assert!(rig.author(&at, closed).is_empty());
            detail(&new, cx);
            assert!(rig.deliver_body(rig.next_body().unwrap(), cx));
            assert_eq!(rig.author(&at, closed).len(), 1);
            assert_eq!(rig.front(&at, cx), current);
            rig.finish(cx);
        }
    }
}

#[gpui::test]
fn a_reinstall_cannot_take_a_body_even_when_the_first_draw_comes_late(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        for already_drawn in [false, true] {
            let rig = Rig::cards(cx);
            let at = At::new(plugin, Point::Banner, "ask");
            rig.change(plugin, &at.surface, json!(card("仅正文")));
            let revision = rig.world.kernel.banner_revision(plugin, "ask").unwrap();
            let queued = already_drawn.then(|| {
                let old = rig.display(&at, cx);
                rig.click(&at, old.entity_id(), confirm())
            });
            let received = rig.reinstall(plugin);
            assert_eq!(rig.world.kernel.banner_revision(plugin, "ask"), Some(revision));
            if let Some(input) = queued {
                assert!(!rig.deliver_body(input, cx));
            } else {
                let old = rig.display(&at, cx);
                detail(&old, cx);
                assert!(rig.next_body().is_none());
            }
            assert_eq!(rig.front(&at, cx), revision);
            assert!(rig.author(&at, &[]).is_empty());
            assert!(fake::lock(&received).is_empty());
            let current = rig.banner(&at, card("仅正文"), cx);
            assert_ne!(rig.front(&at, cx), revision);
            detail(&current, cx);
            assert!(rig.deliver_body(rig.next_body().unwrap(), cx));
            assert_eq!(rig.author(&at, &[]).len(), 1);
            assert_eq!(&*fake::lock(&received), &[Action::of(&"detail")]);
            rig.finish(cx);
        }
    }
}

#[gpui::test]
fn only_the_shown_body_can_send_and_a_plain_told_message_never_qualifies(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let rig = Rig::cards(cx);
        let at = At::new(plugin, Point::Banner, "ask");
        let other = At::new(plugin, Point::Banner, "other");
        let first = rig.banner(&at, card("第一张"), cx);
        let revision = rig.front(&at, cx);
        let second = rig.banner(&other, card("第二张"), cx);
        let waiting = rig.click(&at, first.entity_id(), confirm());
        detail(&second, cx);
        assert!(rig.next_body().is_none());
        rig.island.update(cx, |island, window, cx| island.bring_up(plugin, "other", window, cx)).unwrap();
        cx.run_until_parked();
        rig.front(&other, cx);
        cx.update(|cx| rig.bridge.banner_seen(Some((plugin, "ask")), cx));
        assert!(!rig.deliver_body(waiting, cx));
        for event in [confirm(), retry()] {
            rig.deliver_event(Msg::Told { at: at.clone(), source: first.entity_id(), version: revision, event }, cx);
        }
        assert!(rig.author(&at, &[]).is_empty());
        cx.update(|cx| rig.bridge.banner_seen(Some((plugin, "other")), cx));
        detail(&second, cx);
        assert!(rig.deliver_body(rig.next_body().unwrap(), cx));
        assert_eq!(rig.author(&other, &[]).len(), 1);
        let queued = rig.click(&other, second.entity_id(), confirm());
        rig.island.update(cx, |_, window, cx| {
            rig.bridge.draw(&other, *card("没有来源").content.unwrap(), window, cx);
        }).unwrap();
        assert_eq!(rig.bridge.element(&other).unwrap().entity_id(), second.entity_id());
        assert!(!rig.deliver_body(queued, cx));
        detail(&second, cx);
        assert!(rig.next_body().is_none());
        assert_eq!(rig.author(&other, &[]).len(), 1);
        rig.finish(cx);
    }
}

#[gpui::test]
fn ordinary_progress_and_the_hosts_retry_each_belong_to_their_own_tree(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let rig = Rig::cards(cx);
        let at = At::new(plugin, Point::Banner, "ask");
        let first = rig.banner(&at, ordinary(0.1), cx);
        let old = rig.click(&at, first.entity_id(), retry());
        let current = rig.banner(&at, ordinary(0.8), cx);
        assert!(!rig.deliver_body(old, cx));
        assert!(rig.deliver_body(rig.click(&at, current.entity_id(), retry()), cx));
        assert_eq!(rig.author(&at, &[]).len(), 1);
        let queued = rig.click(&at, current.entity_id(), retry());
        let broken = ordinary(0.9).with_content(Some(Box::new(button("").into())));
        let placeholder = rig.banner(&at, broken, cx);
        assert!(rig.bridge.failed.borrow().contains(&at));
        assert!(!rig.deliver_body(queued, cx));
        rig.deliver_event(Msg::RetryView(at.clone()), cx);
        assert!(rig.bridge.pending_banners.borrow().is_empty());
        let redraw = rig.click(&at, placeholder.entity_id(), retry());
        let duplicate = rig.click(&at, placeholder.entity_id(), retry());
        assert!(rig.deliver_body(redraw, cx));
        cx.run_until_parked();
        let again = rig.bridge.element(&at).unwrap();
        assert_ne!(again.entity_id(), placeholder.entity_id());
        assert!(!rig.deliver_body(duplicate, cx));
        let retired = rig.click(&at, again.entity_id(), retry());
        rig.change(plugin, &at.surface, json!(ordinary(1.0)));
        assert!(!rig.deliver_body(retired, cx));
        assert!(rig.bridge.pending_banners.borrow().is_empty() && rig.next_body().is_none());
        let fixed = rig.display(&at, cx);
        assert!(!rig.bridge.failed.borrow().contains(&at));
        assert!(rig.deliver_body(rig.click(&at, fixed.entity_id(), retry()), cx));
        assert_eq!(rig.author(&at, &[]).len(), 2);
        rig.finish(cx);
    }
}
