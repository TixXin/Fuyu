use std::{cell::RefCell, collections::HashMap, rc::Rc};

use app_kit::{Spec, Theme, image::Trouble, install, stage, textarea::Pasted};
use app_render::{Event, Page};
use fuyu_view::Node;
use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext, VisualTestContext, Window, div, px, size};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::support::set;

type Reply = oneshot::Sender<Result<u64, Trouble>>;

#[derive(Clone)]
pub(super) struct Card {
    pub page: Entity<Page>,
    replies: Rc<RefCell<HashMap<u8, Reply>>>,
    sent: Rc<RefCell<Vec<Value>>>,
}

impl Card {
    fn new(cx: &mut Context<Cards>) -> Self {
        let replies = Rc::new(RefCell::new(HashMap::new()));
        let sent = Rc::new(RefCell::new(Vec::new()));
        let (queued, events) = (replies.clone(), sent.clone());
        let page = cx.new(|_| Page::new(move |event| {
            let Event::Act(act) = event else { panic!("unexpected page event") };
            events.borrow_mut().push(serde_json::to_value(act).unwrap());
        }).keeps(move |pasted, cx| {
            let Pasted::Bytes { bytes, .. } = pasted else { panic!("only in-memory pictures") };
            let [id] = bytes.as_slice() else { panic!("one byte per picture") };
            let (reply, result) = oneshot::channel();
            assert!(queued.borrow_mut().insert(*id, reply).is_none());
            cx.spawn(async move |_| result.await.unwrap_or(Err(Trouble::Broken)))
        }));
        Self { page, replies, sent }
    }

    pub fn take(&self) -> Vec<Value> {
        self.sent.take()
    }

    fn reply(&self, id: u8, result: Result<u64, Trouble>, cx: &mut VisualTestContext) -> bool {
        let reply = self.replies.borrow_mut().remove(&id).expect("picture was accepted");
        let received = reply.send(result).is_ok();
        cx.run_until_parked();
        received
    }

    pub fn finish(&self, id: u8, cx: &mut VisualTestContext) {
        assert!(self.reply(id, Ok(u64::from(id)), cx));
    }

    pub fn fail(&self, id: u8, cx: &mut VisualTestContext) {
        assert!(self.reply(id, Err(Trouble::Broken), cx));
    }

    pub fn late(&self, id: u8, cx: &mut VisualTestContext) {
        self.reply(id, Ok(u64::from(id)), cx);
    }
}

struct Cards(Vec<Card>);

impl Render for Cards {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = self.0.iter().map(|card| card.page.clone());
        stage(Theme::of(cx), div().size_full().flex().flex_col().children(pages))
    }
}

pub(super) fn cards<const N: usize>(cx: &mut TestAppContext, tree: impl Into<Node>) -> ([Card; N], &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (root, cx) = cx.add_window_view(|_, cx| Cards((0..N).map(|_| Card::new(cx)).collect()));
    cx.simulate_resize(size(px(420.0), px(800.0)));
    cx.simulate_accessibility_activation();
    let cards: [Card; N] = cx.update(|_, cx| std::array::from_fn(|i| root.read(cx).0[i].clone()));
    let tree = tree.into();
    for card in &cards {
        set(&card.page, cx, tree.clone());
    }
    (cards, cx)
}
