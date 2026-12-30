use std::{fs, sync::OnceLock};

use app_kernel::Which;
use app_system_net::{DataFolder, Net};
use fuyu_api::PluginRuntime::{Node, Rust};
use serde_json::json;

mod ticket;

use super::*;
use crate::{
    fake::{World, quick},
    market::{Index, Item, List, Moved, Place, Setup, seal::Head, sign::Signature},
};

const ID: &str = "@sample/widget";
const REPO: &str = "https://github.com/sample/widget";

async fn roster(folder: &str, runtime: PluginRuntime) -> World {
    let home = Arc::new(tempfile::tempdir().unwrap());
    let plugins = home.path().join("plugins");
    fs::create_dir_all(&plugins).unwrap();
    let record = json!({
        "plugins": { (ID): {
            "version": "1.0.0", "folder": folder, "since": 10, "runtime": runtime, "market": true, "off": "user"
        } }
    });
    fs::write(plugins.join("roster.json"), record.to_string()).unwrap();
    let world = World::at(home, Arc::default(), quick());
    world.kernel.start(Which::Nothing).await;
    world
}

fn release(version: &str, runtime: PluginRuntime) -> Release {
    let mut record: Release = serde_json::from_value(json!({
        "version": version, "runtime": runtime, "repository": REPO, "commit": "1".repeat(40),
        "url": "https://example.invalid/fictional.fuyu", "size": 5, "sha256": "a".repeat(64),
        "publishedAt": "1970-01-01T00:00:00Z", "title": {"zh": "样例", "en": "Example"},
        "summary": {"zh": "说明", "en": "Details"}, "icon": "puzzle"
    })).unwrap();
    record.version = version.parse().unwrap();
    record
}

fn market(world: &World, runtime: PluginRuntime) -> Arc<Market> {
    with_events(world, runtime, |_| {})
}

fn with_events(world: &World, runtime: PluginRuntime, notify: impl Fn(&Market) + Send + Sync + 'static) -> Arc<Market> {
    let reference = Arc::new(OnceLock::<std::sync::Weak<Market>>::new());
    let weak = Arc::clone(&reference);
    let sources = Arc::new(DataFolder(Arc::new(|_| PathBuf::new())));
    let market = Market::open(Setup {
        kernel: Arc::clone(&world.kernel),
        net: Net::new("offline-test", sources, Arc::new(|_| {})),
        data: world.home.path(),
        place: Place { folder: "https://example.invalid".into(), mirrors: Vec::new(), ..Place::default() },
        version: "1.0.0",
        now: || 0,
        locale: Box::new(|| "zh".into()),
        tell: Box::new(move || {
            if let Some(market) = weak.get().and_then(std::sync::Weak::upgrade) {
                notify(&market);
            }
        }),
    }).unwrap();
    reference.set(Arc::downgrade(&market)).unwrap();
    let head: Head = serde_json::from_value(json!({
        "format": 4, "serial": 1, "generatedAt": "1970-01-01T00:00:00Z", "expires": "1970-01-02T00:00:00Z"
    })).unwrap();
    let listing = Listing {
        id: ID.into(), official: false, publisher: "sample".into(),
        author_keys: Vec::new(), releases: vec![release("2.0.0", runtime)],
    };
    let mut now = market.now();
    Arc::make_mut(&mut now.revoked).head = Some(head.clone());
    now.index = Some(Arc::new(Index { head, revoked_serial: 1, listings: vec![listing], unread: Vec::new() }));
    drop(now);
    market
}

fn change(market: &Market, edit: impl FnOnce(&mut Listing)) {
    let mut now = market.now();
    let mut index = Index::clone(now.index.as_ref().unwrap());
    index.head.serial += 1;
    edit(&mut index.listings[0]);
    now.index = Some(Arc::new(index));
}

fn shown(market: &Market) -> (Item, Offer) {
    let (item, offer) = market.shelf_with_offers().items.pop().unwrap();
    (item, offer.unwrap())
}

async fn stale(market: &Market, offer: &Offer) {
    assert_eq!(market.put_offer(offer).await, Err(OfferError::Stale));
    assert!(!market.kept.downloads().exists());
    let now = market.now();
    assert!(now.doing.is_empty() && now.using_node.is_empty() && now.stuck.is_empty());
}

#[tokio::test]
async fn both_runtimes_keep_the_displayed_install_and_update_across_progress_and_refresh() {
    for runtime in [Rust, Node] {
        for installed in [false, true] {
            let world = if installed { roster("first", runtime).await } else { World::new() };
            let market = market(&world, runtime);
            let (item, offer) = shown(&market);
            assert_eq!(market.shelf().items.as_slice(), std::slice::from_ref(&item));
            assert_eq!(item.installed.as_deref(), installed.then_some("1.0.0"));
            assert_eq!(item.can_update, installed);
            assert_eq!((item.version.as_str(), item.runtime), ("2.0.0", runtime));
            market.review_offer(&offer).unwrap();
            let busy = market.busy(ID).unwrap();
            market.does(ID, Doing::Downloading { have: 3, all: 5 });
            change(&market, |listing| listing.releases.push(release("0.9.0", Rust)));
            let (again, same) = shown(&market);
            assert_ne!(item.doing, again.doing);
            assert!(offer.same_candidate(&same));
            market.review_offer(&offer).unwrap();
            drop(busy);
            assert!(!market.kept.downloads().exists());
            world.kernel.close().await;
        }
    }
}

#[tokio::test]
async fn identical_display_does_not_allow_a_repacked_release_or_a_new_runtime() {
    let world = World::new();
    let market = market(&world, Rust);
    let (item, before) = shown(&market);
    change(&market, |listing| listing.releases[0].sha256 = "b".repeat(64));
    let (after, repacked) = shown(&market);
    assert_eq!(item, after);
    assert!(!before.same_candidate(&repacked));
    stale(&market, &before).await;
    change(&market, |listing| listing.releases[0].runtime = Node);
    stale(&market, &repacked).await;
    let (_, node) = shown(&market);
    change(&market, |listing| listing.releases[0] = release("3.0.0", Node));
    stale(&market, &node).await;
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn an_intervening_install_and_removal_require_a_fresh_click_and_keep_the_current_error() {
    let world = World::new();
    let market = market(&world, Rust);
    let (_, first) = shown(&market);
    let current_error = Stuck::Disk("fictional".into());
    market.now().known.entry(ID.into()).or_default().installed_once = true;
    market.now().stuck.insert(ID.into(), current_error.clone());
    assert_eq!(market.put_offer(&first).await, Err(OfferError::Stale));
    let (item, again) = shown(&market);
    assert_eq!(item.stuck, Some(current_error));
    assert!(!first.same_candidate(&again));
    market.review_offer(&again).unwrap();
    assert!(!market.kept.downloads().exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn switching_channels_even_without_a_new_winner_or_losing_the_catalog_stops_the_click() {
    let world = World::new();
    let market = market(&world, Node);
    let (item, stable) = shown(&market);
    market.now().chosen.beta.insert(ID.into());
    let (beta, changed) = shown(&market);
    assert_eq!(item.version, beta.version);
    assert!(!stable.same_candidate(&changed));
    stale(&market, &stable).await;
    market.now().index = None;
    stale(&market, &changed).await;
    assert!(market.shelf_with_offers().items.is_empty());
    world.kernel.close().await;
}

#[tokio::test]
async fn withdrawal_and_an_installed_version_used_only_for_display_have_no_offer() {
    let world = roster("first", Node).await;
    let market = market(&world, Node);
    let (_, offer) = shown(&market);
    change(&market, |listing| listing.releases.push(release("1.0.0", Node)));
    let list: List = serde_json::from_value(json!({
        "format": 4, "serial": 2, "generatedAt": "1970-01-01T00:00:00Z", "expires": "1970-01-02T00:00:00Z",
        "entries": [{"id": "withdraw", "name": ID, "version": "2.0.0", "level": "disable",
            "reason": {"zh": "已撤下", "en": "Removed"}}], "withdrawn": []
    })).unwrap();
    Arc::make_mut(&mut market.now().revoked).add(list);
    let (item, none) = market.shelf_with_offers().items.pop().unwrap();
    assert_eq!(item.version, "1.0.0");
    assert!(!item.can_update && none.is_none());
    stale(&market, &offer).await;
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn confirmation_follows_only_the_exact_move_from_the_exact_original_source() {
    let world = roster("first", Rust).await;
    let market = market(&world, Rust);
    let pin = |repository: &str| {
        market.now().known.get_mut(ID).unwrap().pin.repository = repository.into();
    };
    pin("https://github.com/sample/old");
    let (item, offer) = shown(&market);
    assert_eq!(item.moved, Some(Moved::Repository));
    assert_eq!(market.put_offer(&offer).await, Err(OfferError::NeedsConfirmation(Moved::Repository)));
    let yes = offer.confirm_move();
    assert!(yes.same_candidate(&offer));
    market.review_offer(&yes).unwrap();
    change(&market, |listing| listing.releases[0].repository = "https://github.com/sample/other".into());
    let (again, other) = shown(&market);
    assert_eq!(item, again);
    stale(&market, &yes).await;
    market.review_offer(&other.confirm_move()).unwrap();
    pin("https://github.com/sample/another");
    stale(&market, &other.confirm_move()).await;
    let (_, another) = shown(&market);
    pin("https://github.com/sample/other");
    assert_eq!(shown(&market).0.moved, Some(Moved::Signer));
    stale(&market, &another.confirm_move()).await;
    let (_, signer) = shown(&market);
    change(&market, |listing| {
        listing.releases[0].author_signature = Some(Signature { key_id: "other".into(), signature: "fictional".into() });
    });
    assert_eq!(shown(&market).0.moved, Some(Moved::Signer));
    stale(&market, &signer.confirm_move()).await;
    world.kernel.close().await;
}

#[tokio::test]
async fn an_update_cannot_turn_into_a_first_install_or_overwrite_a_same_version_reinstall() {
    let old = roster("original", Rust).await;
    let (_, before) = old.kernel.plugins_with_switches().pop().unwrap();
    for current in [World::new(), roster("replacement", Rust).await, roster("original", Node).await] {
        let market = market(&current, Rust);
        let (index, _) = market.index().unwrap();
        let listing = index.get(ID).unwrap();
        let update = Offer::new(&market, listing, &listing.releases[0], Some(&before), false, None, None);
        let (_, offered_now) = shown(&market);
        assert!(!update.same_candidate(&offered_now));
        stale(&market, &update).await;
        market.review_offer(&offered_now).unwrap();
        if !current.kernel.plugins().is_empty() {
            let first = Offer::new(&market, listing, &listing.releases[0], None, false, None, None);
            stale(&market, &first).await;
        }
        current.kernel.close().await;
    }
    old.kernel.close().await;
}

#[tokio::test]
async fn a_busy_worker_and_a_new_candidate_at_the_front_of_the_queue_cannot_report_success() {
    let world = World::new();
    let market = with_events(&world, Node, |market| {
        if market.now().doing.get(ID) == Some(&Doing::Waiting) {
            change(market, |listing| listing.releases[0] = release("2.1.0", Node));
        }
    });
    let (_, first) = shown(&market);
    let queued = market.put_offer(&first);
    assert!(market.now().doing.is_empty());
    assert_eq!(queued.await, Err(OfferError::Stale));
    let (_, second) = shown(&market);
    assert!(!first.same_candidate(&second));
    let busy = market.busy(ID).unwrap();
    assert_eq!(market.put_offer(&second).await, Err(OfferError::Failed(Stuck::Busy)));
    drop(busy);
    assert!(!market.kept.downloads().exists());
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn a_queued_confirmation_and_the_post_download_check_reject_a_new_build() {
    let world = roster("original", Rust).await;
    let market = market(&world, Node);
    market.now().known.get_mut(ID).unwrap().pin.repository = "https://github.com/sample/old".into();
    let (_, first) = shown(&market);
    let yes = first.confirm_move();
    let queued = market.put_offer(&yes);
    change(&market, |listing| listing.releases[0].commit = "2".repeat(40));
    assert_eq!(queued.await, Err(OfferError::Stale));
    let (_, current) = shown(&market);
    let accepted = current.confirm_move();
    market.review_offer(&accepted).unwrap();
    let busy = market.busy(ID).unwrap();
    market.does(ID, Doing::Downloading { have: 5, all: 5 });
    change(&market, |listing| listing.releases[0].sha256 = "c".repeat(64));
    let result = market.before_unpack(ID, Ok(vec![0; 5]), false, Some(&accepted));
    assert_eq!(result.map_err(OfferError::from), Err(OfferError::Stale));
    assert_eq!(market.now().doing.get(ID), Some(&Doing::Downloading { have: 5, all: 5 }));
    drop(busy);
    assert!(!market.kept.downloads().exists());
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn a_refresh_when_installation_is_announced_still_stops_before_unpacking() {
    let world = World::new();
    let market = with_events(&world, Node, |market| {
        if market.now().doing.get(ID) == Some(&Doing::Installing) {
            change(market, |listing| listing.releases[0].url = "https://example.invalid/changed".into());
        }
    });
    let (_, offer) = shown(&market);
    let busy = market.busy(ID).unwrap();
    let result = market.before_unpack(ID, Ok(vec![0; 5]), false, Some(&offer));
    assert_eq!(result.map_err(OfferError::from), Err(OfferError::Stale));
    drop(busy);
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn delisting_does_not_repair_node_or_reuse_an_old_click_on_another_market() {
    let world = roster("original", Node).await;
    let first = market(&world, Node);
    let other = market(&world, Node);
    let (_, offer) = shown(&first);
    stale(&other, &offer).await;
    change(&first, |listing| listing.releases.clear());
    assert!(first.shelf_with_offers().items.is_empty());
    stale(&first, &offer).await;
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn cancelling_an_active_put_stops_immediately_and_clears_busy_state() {
    let world = World::new();
    let market = market(&world, Rust);
    assert!(!market.cancel(ID));
    let busy = market.busy(ID).unwrap();
    let cancelled = Arc::clone(&busy.stop);
    assert!(market.cancel(ID));
    assert!(cancelled.is_set());
    let done = tokio::time::timeout(
        Duration::from_secs(1),
        while_wanted(None, Some(&busy.stop), std::future::pending::<Result<(), Stuck>>()),
    ).await.unwrap();
    assert_eq!(done, Err(Stuck::NothingNewer));
    drop(busy);
    {
        let now = market.now();
        assert!(now.doing.is_empty() && now.cancels.is_empty() && now.using_node.is_empty());
    }
    world.kernel.close().await;
}
