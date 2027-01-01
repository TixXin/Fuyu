use std::sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering::SeqCst}};

use app_kernel::Preferences;
use futures::channel::oneshot;
use gpui::{Role, TestAppContext};

use super::*;
use crate::{
    Desk, Doing, MARKET, Seller, Shop, ShopListing, ShopReader, Stock, Target,
    tests::{lock, screen::{nodes, open_on, press, press_starting, wait}, shop::good},
};

const ID: &str = "demo/paper";
type Reply = oneshot::Sender<Result<Option<String>, PutError>>;

#[derive(Default)]
struct Counter {
    by_id: AtomicUsize,
    sent: Mutex<Vec<(Arc<AtomicUsize>, Reply)>>,
}

impl Seller for Counter {
    fn shop(&self) -> Shop {
        Shop { stock: Stock::Ready, goods: vec![good(ID, None)], ..Shop::default() }
    }

    fn shop_reader(self: Arc<Self>) -> Option<ShopReader> {
        Some(ShopReader::with_tickets(
            || ShopListing {
                stock: Stock::Ready, rows: vec![(good(ID, None), Some(()))],
                by_itself: false, is_checking: false, checked: None, hitch: None,
            },
            |_, _| true,
            |_| (),
            |states| {
                let calls = Arc::new(AtomicUsize::new(0));
                (calls.clone(), move || {
                    calls.fetch_add(1, SeqCst);
                    states.requested
                })
            },
            move |_, worker| {
                let (send, reply) = oneshot::channel();
                lock(&self.sent).push((worker.expect("a request must have its own stop"), send));
                Box::pin(async move { reply.await.unwrap() })
            },
        ))
    }

    fn cancel_put(&self, _: &str) { self.by_id.fetch_add(1, SeqCst); }
    fn put(&self, _: &str, _: bool) -> Doing { unreachable!() }
    fn check(&self) -> Doing { unreachable!() }
    fn update_by_itself(&self, _: bool) -> Result<(), String> { unreachable!() }
    fn take_betas(&self, _: &str, _: bool) -> Result<(), String> { unreachable!() }
    fn turned_on(&self) {}
}

fn offer(view: &FreshSettings) -> Request {
    let row = view.known.offered_shop.as_ref().unwrap().for_plugin(ID).unwrap();
    Request {
        id: ID.to_owned(),
        offer: row.offer.unwrap().clone(),
        action: Word::ShopInstall,
        moved: None,
        place: Place::of(view, false),
        target: target(row.good, Lang::En),
    }
}

#[gpui::test]
fn stop_before_dispatch_and_old_events_do_not_reach_a_retry(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Desk::new(Preferences::open(dir.path().join("desk.json")).0));
    let counter = Arc::new(Counter::default());
    source.market_ready(counter.clone());
    let (view, cx) = open_on(app, source, Target::Page(MARKET), 980.0);
    wait(cx);
    let (old, number, stop) = view.update(cx, |view, cx| {
        let old = offer(view);
        view.submit_offer(old.clone(), cx);
        let pending = &view.market.offers.pending[ID];
        let (number, stop) = (pending.number, pending.stop.clone());
        view.cancel_offer(ID, Some(number), &old.offer, cx);
        (old, number, stop)
    });
    cx.run_until_parked();
    assert!(lock(&counter.sent).is_empty());
    assert_eq!(counter.by_id.load(SeqCst), 0);
    assert!(nodes(cx).iter().any(|n| n.role() == Role::Status && n.label().unwrap_or_default().contains("Download cancelled")));
    wait(cx);
    press_starting(cx, Role::Button, "Install · demo/paper");
    let (calls, reply) = lock(&counter.sent).pop().unwrap();
    view.update(cx, |view, cx| {
        assert!(old.offer.same_candidate(&offer(view).offer));
        view.cancel_offer(ID, Some(number), &old.offer, cx);
        view.finish_offer(&stop, old, Ok(PutOutcome::Stopped), cx);
        assert!(view.busy.contains_key(ID));
    });
    assert_eq!(calls.load(SeqCst), 0);
    press(cx, Role::Button, "demo/paper: Cancel");
    wait(cx);
    press(cx, Role::Button, "demo/paper: Cancel");
    assert_eq!(calls.load(SeqCst), 1);
    assert!(view.read_with(cx, |view, _| view.market.is_putting(ID)));
    reply.send(Ok(Some("2.0.1".into()))).unwrap();
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.busy.contains_key(ID)));
    assert!(nodes(cx).iter().any(|n| n.role() == Role::Status
        && n.label().is_some_and(|label| label.contains("2.0.1") && label.contains("Installed"))));
    assert_eq!(counter.by_id.load(SeqCst), 0);
}

#[gpui::test]
fn two_windows_have_separate_tickets_for_the_same_offer(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Desk::new(Preferences::open(dir.path().join("desk.json")).0));
    let counter = Arc::new(Counter::default());
    source.market_ready(counter.clone());
    let mut other = app.clone();
    let (first, a) = open_on(app, source.clone(), Target::Page(MARKET), 980.0);
    let (second, b) = open_on(&mut other, source, Target::Page(MARKET), 980.0);
    wait(a);
    wait(b);
    press_starting(a, Role::Button, "Install · demo/paper");
    let (a_calls, a_reply) = lock(&counter.sent).pop().unwrap();
    press_starting(b, Role::Button, "Install · demo/paper");
    let (b_calls, b_reply) = lock(&counter.sent).pop().unwrap();
    let a_stop = first.read_with(a, |v, _| v.market.offers.pending[ID].stop.clone());
    assert!(second.read_with(b, |v, _| !v.market.offers.pending[ID].stop.same_request(&a_stop)));
    press(b, Role::Button, "demo/paper: Cancel");
    assert_eq!(a_calls.load(SeqCst), 0);
    assert_eq!(b_calls.load(SeqCst), 1);
    b_reply.send(Ok(None)).unwrap();
    b.run_until_parked();
    assert!(!second.read_with(b, |v, _| v.market.is_putting(ID)));
    assert!(first.read_with(a, |v, _| v.market.is_putting(ID) && v.busy.contains_key(ID)));
    a_reply.send(Ok(Some("2.0.0".into()))).unwrap();
    a.run_until_parked();
    assert!(!first.read_with(a, |v, _| v.market.is_putting(ID)));
    assert_eq!(counter.by_id.load(SeqCst), 0);
}
