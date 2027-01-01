use std::{future::ready, path::PathBuf, sync::Mutex};

use app_kernel::Preferences;
use app_market::market::{Doing, Market, Moved as Was, Place, Setup, State};
use app_shell_settings::{Desk, Going, Moved, Seller, ShopOffer, Source, Stock};
use app_system_net::{DataFolder, Net};
use futures::{FutureExt, executor::block_on};
use fuyu_api::{PluginRuntime::{self, Node, Rust}, Words};

use super::*;
use crate::{market::Stall, offer::fake::{World, lock}};

fn stall(world: &World, folder: &str) -> Arc<Stall> {
    let sources = Arc::new(DataFolder(Arc::new(|_| PathBuf::new())));
    let market = Market::open(Setup {
        kernel: Arc::clone(&world.kernel),
        net: Net::new("offline-test", sources, Arc::new(|_| {})),
        data: &world.home.path().join(folder),
        place: Place::default(),
        version: "1.0.0",
        now: || 0,
        locale: Box::new(|| "zh".into()),
        tell: Box::new(|| {}),
    }).unwrap();
    Arc::new(Stall { market, runtime: Handle::current() })
}

#[tokio::test]
async fn desk_registers_the_live_reader_and_releases_it_with_its_seller() {
    let world = World::new();
    let desk = Desk::new(Preferences::open(world.home.path().join("settings.json")).0);
    assert!(desk.shop_with_offers().is_none());
    let first = stall(&world, "first");
    let old = Arc::downgrade(&first.market);
    let expected = first.shop();
    desk.market_ready(first);
    let source: &dyn Source = &desk;
    let shown = source.shop_with_offers().unwrap();
    assert_eq!(shown.shop(), &expected);
    assert_eq!(shown.shop().stock, Stock::Never);
    assert_eq!(shown.rows().len(), 0);
    assert!(source.node_manager().is_some());
    source.update_by_itself(false).unwrap();
    assert!(!source.shop_with_offers().unwrap().shop().by_itself);
    assert!(shown.shop().by_itself);

    let second = stall(&world, "second");
    let current = Arc::downgrade(&second.market);
    desk.market_ready(second);
    assert!(old.upgrade().is_none());
    let next = source.shop_with_offers().unwrap();
    assert!(next.shop().by_itself);
    drop(desk);
    assert!(current.upgrade().is_none());
    world.kernel.close().await;
}

fn item(id: &str, runtime: PluginRuntime) -> Item {
    Item {
        id: id.into(),
        runtime,
        title: Words::new("时钟".into(), "Clock".into()),
        summary: Words::new("显示时间".into(), "Show time".into()),
        icon: "<svg></svg>".into(),
        publisher: format!("publisher-{id}"),
        official: runtime == Rust,
        categories: vec!["tools".into(), "time".into()],
        version: "2.0.0".into(),
        notes: Words::new("新版".into(), "New version".into()),
        pictures: Vec::new(),
        size: 1234,
        needs: vec!["time/v1".into()],
        part_of: None,
        company: Default::default(),
        bundle: None,
        web_window: None,
        native_page: None,
        installed: None,
        can_update: false,
        moved: None,
        beta: false,
        has_beta: true,
        doing: None,
        stuck: None,
        retrying: false,
        node: None,
    }
}

#[tokio::test]
async fn listing_keeps_display_only_rows_duplicates_and_progress_in_place() {
    let reader = reader(
        Handle::current(),
        || {
            let mut waiting = item("duplicate", Rust);
            waiting.doing = Some(Doing::Waiting);
            let mut displayed = item("only", Node);
            displayed.installed = Some("2.0.0".into());
            displayed.beta = true;
            displayed.doing = Some(Doing::Downloading { have: 3, all: 8 });
            displayed.stuck = Some(Stuck::Withdrawn("gone".into()));
            let mut installing = item("duplicate", Node);
            installing.doing = Some(Doing::Installing);
            listing_of(OfferedShelf {
                state: State::Ready,
                items: vec![(waiting, None), (displayed, None), (installing, None)],
                by_itself: true,
                is_checking: true,
                checked: Some(31),
                trouble: Some(Stuck::Offline("offline".into())),
            })
        },
        Offer::same_candidate,
        Offer::confirm_move,
        |_| ready(Err(OfferError::Stale)),
    );
    let shown = reader.read();
    let shop = shown.shop();
    assert_eq!((shop.stock, shop.checked, &shop.hitch), (Stock::Ready, Some(31), &Some(Hitch::Offline)));
    assert!(shop.by_itself && shop.is_checking);
    let rows: Vec<_> = shown.rows().collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].good.going, Some(Going::Waiting));
    assert_eq!(rows[2].good.going, Some(Going::Installing));
    assert!(matches!(rows[0].offer, Err(PutError::Ambiguous)));
    assert!(matches!(rows[2].offer, Err(PutError::Ambiguous)));
    assert!(matches!(shown.for_plugin("duplicate"), Err(PutError::Ambiguous)));
    assert!(matches!(shown.for_plugin("unknown"), Err(PutError::Missing)));
    let only = shown.for_plugin("only").unwrap();
    assert!(matches!(only.offer, Err(PutError::Missing)));
    let good = only.good;
    assert_eq!(good.runtime, Node);
    assert_eq!(good.title.zh, "时钟");
    assert_eq!(good.summary.en, "Show time");
    assert_eq!(good.notes.zh, "新版");
    assert!(good.icon.is_some());
    assert_eq!(good.categories, ["tools", "time"]);
    assert_eq!(good.publisher, "publisher-only");
    assert!(!good.official && good.beta && good.has_beta && !good.can_update);
    assert_eq!(good.version, "2.0.0");
    assert_eq!(good.size, 1234);
    assert_eq!(good.needs, ["time/v1"]);
    assert_eq!(good.installed.as_deref(), Some("2.0.0"));
    assert_eq!(good.going, Some(Going::Downloading(0.375)));
    assert_eq!(good.hitch, Some(Hitch::Withdrawn("gone".into())));
    let old = listing_of(OfferedShelf { state: State::TooOld, checked: Some(-1), ..Default::default() });
    assert_eq!((old.stock, old.checked), (Stock::TooOld, None));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ticket {
    package: &'static str,
    installation: u8,
    paint: u8,
    confirmed: bool,
}

impl Ticket {
    fn new(package: &'static str) -> Self {
        Self { package, installation: 0, paint: 0, confirmed: false }
    }

    fn same_candidate(&self, other: &Self) -> bool {
        self.package == other.package && self.installation == other.installation
    }

    fn confirm_move(&self) -> Self {
        Self { confirmed: true, ..*self }
    }
}

type Rows = Vec<(Item, Option<Ticket>)>;
type Reply = Result<String, OfferError>;

fn scripted(runtime: Handle, shelves: Vec<Rows>, calls: Vec<(Ticket, Reply)>) -> ShopReader {
    let shelves = Mutex::new(shelves.into_iter());
    let calls = Mutex::new(calls.into_iter());
    reader(
        runtime,
        move || ShopListing {
            rows: lock(&shelves).next().expect("不应重新读货架").into_iter().map(row).collect(),
            stock: Stock::Ready,
            by_itself: false,
            is_checking: false,
            checked: None,
            hitch: None,
        },
        Ticket::same_candidate,
        Ticket::confirm_move,
        move |offer| {
            let (expected, reply) = lock(&calls).next().expect("不应再次提交");
            assert_eq!(*offer, expected);
            ready(reply)
        },
    )
}

fn offer(reader: &ShopReader) -> ShopOffer {
    reader.read().for_plugin("clock").unwrap().offer.unwrap().clone()
}

#[tokio::test]
async fn same_title_and_version_keep_each_runtime_bound_even_when_sorted() {
    let rust = Ticket::new("wasm");
    let node = Ticket::new("node");
    let rows = vec![
        (item("z", Node), Some(node)),
        (item("duplicate", Rust), Some(rust)),
        (item("display", Rust), None),
        (item("duplicate", Node), None),
        (item("a", Rust), Some(rust)),
    ];
    let reader = scripted(Handle::current(), vec![rows], vec![
        (rust, Ok("2.0.0+wasm.3".into())),
        (node, Ok("2.0.0+node.5".into())),
    ]);
    let shown = reader.read();
    let mut rows: Vec<_> = shown.rows().filter(|row| row.offer.is_ok()).collect();
    rows.sort_by_key(|row| &row.good.id);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].good.title, rows[1].good.title);
    assert_eq!(rows[0].good.version, rows[1].good.version);
    assert_eq!((rows[0].good.runtime, rows[1].good.runtime), (Rust, Node));
    assert!(rows[0].good.official && !rows[1].good.official);
    assert!(matches!(shown.for_plugin("duplicate"), Err(PutError::Ambiguous)));
    assert!(matches!(shown.for_plugin("display").unwrap().offer, Err(PutError::Missing)));
    let a = rows[0].offer.as_ref().unwrap();
    let z = shown.for_plugin("z").unwrap().offer.unwrap();
    assert!(!a.same_candidate(z));
    assert_eq!(z.put_confirmed().await, Err(PutError::Stale));
    assert_eq!(a.put().await, Ok("2.0.0+wasm.3".into()));
    assert_eq!(z.put().await, Ok("2.0.0+node.5".into()));
}

#[tokio::test]
async fn repaint_keeps_identity_but_repacking_or_reinstalling_invalidates_the_click() {
    for runtime in [Rust, Node] {
        let mut update = item("clock", runtime);
        update.installed = Some("1.0.0".into());
        update.can_update = true;
        let mut downloading = update.clone();
        downloading.doing = Some(Doing::Downloading { have: 3, all: 4 });
        let first = Ticket { installation: 1, ..Ticket::new("build-a") };
        let progress = Ticket { paint: 1, ..first };
        let repacked = Ticket { package: "build-b", ..first };
        let reinstalled = Ticket { installation: 2, ..repacked };
        let shelves = vec![
            vec![(update.clone(), Some(first))],
            vec![(downloading, Some(progress))],
            vec![(update.clone(), Some(repacked))],
            vec![(update, Some(reinstalled))],
        ];
        let reader = scripted(Handle::current(), shelves, vec![
            (progress, Err(OfferError::Failed(Stuck::Busy))),
            (first, Err(OfferError::Stale)),
            (repacked, Err(OfferError::Stale)),
            (reinstalled, Ok("2.0.0".into())),
        ]);
        let original = offer(&reader);
        let pending = original.put();
        let painted = reader.read();
        let redraw = painted.for_plugin("clock").unwrap();
        assert_eq!(redraw.good.going, Some(Going::Downloading(0.75)));
        assert!(redraw.good.can_update);
        let same = redraw.offer.unwrap();
        assert!(original.same_candidate(same));
        assert_eq!(same.put().await, Err(PutError::Busy));
        let replacement = offer(&reader);
        assert!(!original.same_candidate(&replacement));
        assert_eq!(pending.await, Err(PutError::Stale));
        let current = offer(&reader);
        assert!(!replacement.same_candidate(&current));
        assert_eq!(replacement.put().await, Err(PutError::Stale));
        assert_eq!(current.put().await, Ok("2.0.0".into()));
    }
}

#[tokio::test]
async fn a_second_move_with_the_same_reason_cannot_reuse_the_first_consent() {
    for (was, reason) in [(Was::Repository, Moved::Repository), (Was::Signer, Moved::Signer)] {
        let mut update = item("clock", Node);
        update.installed = Some("1.0.0".into());
        update.can_update = true;
        update.moved = Some(was);
        let first = Ticket::new("source-b");
        let second = Ticket::new("source-c");
        let reader = scripted(Handle::current(), vec![
            vec![(update.clone(), Some(first))],
            vec![(update, Some(second))],
        ], vec![
            (first, Err(OfferError::NeedsConfirmation(was))),
            (first.confirm_move(), Err(OfferError::Stale)),
            (second, Err(OfferError::Failed(Stuck::Moved(was)))),
            (second.confirm_move(), Ok("2.0.0".into())),
            (second, Err(OfferError::NeedsConfirmation(was))),
        ]);
        let before = reader.read();
        let row = before.for_plugin("clock").unwrap();
        assert_eq!(row.good.moved, Some(reason));
        let old = row.offer.unwrap();
        assert_eq!(old.put().await, Err(PutError::NeedsConfirmation(reason)));
        let consent = old.put_confirmed();
        let after = reader.read();
        assert_eq!(before.shop(), after.shop());
        let new = after.for_plugin("clock").unwrap().offer.unwrap();
        assert!(!old.same_candidate(new));
        assert_eq!(consent.await, Err(PutError::Stale));
        assert_eq!(new.put().await, Err(PutError::NeedsConfirmation(reason)));
        assert_eq!(new.put_confirmed().await, Ok("2.0.0".into()));
        assert_eq!(new.put().await, Err(PutError::NeedsConfirmation(reason)));
    }
}

#[tokio::test]
async fn a_completed_worker_still_returns_the_market_failure() {
    for (why, expected) in [
        (Stuck::NothingNewer, PutError::Stale),
        (Stuck::Expired, PutError::Stale),
        (Stuck::Busy, PutError::Busy),
        (Stuck::Disk("full".into()), PutError::WriteFailed("full".into())),
        (Stuck::Offline("down".into()), PutError::Failed(Hitch::Offline)),
        (Stuck::NotTrusted("details".into()), PutError::Failed(Hitch::NotTrusted)),
        (Stuck::Behind("old".into()), PutError::Failed(Hitch::Behind)),
        (Stuck::Damaged("bad".into()), PutError::Failed(Hitch::Damaged)),
        (Stuck::Withdrawn("gone".into()), PutError::Failed(Hitch::Withdrawn("gone".into()))),
        (Stuck::Refused("stop".into()), PutError::Failed(Hitch::Other("stop".into()))),
    ] {
        let ticket = Ticket::new("clock");
        let reader = scripted(
            Handle::current(),
            vec![vec![(item("clock", Node), Some(ticket))]],
            vec![(ticket, Err(OfferError::Failed(why)))],
        );
        assert_eq!(offer(&reader).put().await, Err(expected));
    }
}

#[test]
fn closing_the_reader_blocks_queued_clicks_but_keeps_an_active_result() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let ticket = Ticket::new("clock");
    let reader = scripted(
        runtime.handle().clone(),
        vec![vec![(item("clock", Rust), Some(ticket))]],
        vec![(ticket, Ok("2.0.0+build.17".into()))],
    );
    let shown = offer(&reader);
    let queued = shown.put();
    let mut active = shown.put();
    assert!((&mut active).now_or_never().is_none());
    drop(reader);
    assert_eq!(block_on(queued), Err(PutError::Unavailable));
    assert_eq!(block_on(shown.put()), Err(PutError::Unavailable));
    assert_eq!(runtime.block_on(active), Ok("2.0.0+build.17".into()));
}

#[test]
fn shutdown_before_the_worker_runs_is_unavailable_even_with_a_live_reader() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let ticket = Ticket::new("clock");
    let reader = scripted(
        runtime.handle().clone(),
        vec![vec![(item("clock", Node), Some(ticket))]],
        vec![(ticket, Ok("2.0.0".into()))],
    );
    let mut pending = offer(&reader).put();
    assert!((&mut pending).now_or_never().is_none());
    drop(runtime);
    assert_eq!(block_on(pending), Err(PutError::Unavailable));
}
