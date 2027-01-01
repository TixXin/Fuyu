use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, OnceLock, Weak},
};

use fuyu_api::{Closed, DeliveryState, Point, Surface, view::{self, Action}};
use serde_json::value::RawValue;
use tokio::{sync::watch, time::Instant};

use crate::{Kernel, Package, lock, shared::Shared, unit::Msg};

mod banner_rows;
mod body;
mod close;
mod line;
mod trail_stamp;
mod trail_time;
pub(crate) use body::BodyCard;
pub(crate) use line::{LineAcceptance, LineExpiry, LinePublisher};
pub use trail_stamp::TrailStamp;
pub(crate) use trail_time::TrailDeadline;

#[derive(Debug, Clone)]
pub struct Placed {
    pub plugin: Arc<str>,
    pub surface: Surface,
    pub content: Arc<RawValue>,
    pub revision: u64,
    pub by_user: bool,
}

struct Stored {
    delivery: Option<DeliveryState>,
    acted: bool,
    pending: Weak<Reservation>,
    answer_owner: Weak<Package>,
    recipient: Option<crate::unit::BannerRecipient>,
    has_body: bool,
    line: Option<Box<LinePublisher>>,
    presses: Box<[(Action, String)]>,
    trail: Option<Box<trail_stamp::StoredTrail>>,
    content: Arc<RawValue>,
    revision: u64,
    run: u64,
    by_user: bool,
}

#[derive(Default)]
struct Publisher<'a> {
    answer_owner: Weak<Package>,
    line: Option<Box<LinePublisher>>,
    accepting: Option<&'a mut LineAcceptance>,
}

#[derive(Default)]
struct Table {
    revision: u64,
    notices: BTreeMap<(Arc<str>, Surface), u64>,
    lines: line::LineState,
    all: BTreeMap<(Arc<str>, Surface), Stored>,
}

#[derive(Default)]
pub(crate) struct Board(Mutex<Table>, OnceLock<Weak<Shared>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerOutcome {
    Queued,
    NotQueued,
    Unknown,
    Stale,
}

#[derive(Clone)]
#[must_use]
pub struct AnswerTicket(Arc<Submission>);

struct Submission {
    shared: Weak<Shared>,
    key: (Arc<str>, Surface),
    revision: u64,
    choice: AnswerChoice,
    receipt: OnceLock<watch::Receiver<AnswerOutcome>>,
}

pub(crate) enum AnswerChoice {
    Button(usize),
    Pressed((Action, String)),
}

#[derive(Default)]
struct Reservation {
    closed_as_acted: OnceLock<()>,
}

pub(crate) struct AnswerClaim {
    request: Arc<Submission>,
    token: Arc<Reservation>,
    pub owner: Weak<Package>,
    pub pressed: Instant,
}

pub(crate) struct PendingAnswer {
    claim: Option<AnswerClaim>,
    reply: watch::Sender<AnswerOutcome>,
}

impl PendingAnswer {
    pub fn receive(mut self) -> (AnswerClaim, watch::Sender<AnswerOutcome>) {
        (self.claim.take().unwrap(), self.reply.clone())
    }
}

impl Drop for PendingAnswer {
    fn drop(&mut self) {
        if let Some(claim) = self.claim.take() {
            drop(claim);
            self.reply.send_replace(AnswerOutcome::NotQueued);
        }
    }
}

pub(crate) struct Admission<'a> {
    table: MutexGuard<'a, Table>,
    key: Option<&'a (Arc<str>, Surface)>,
}

impl Admission<'_> {
    pub fn queued(mut self) {
        let Some(key) = self.key else { return };
        let item = self.table.all.get_mut(key).unwrap();
        item.acted = true;
        item.pending = Weak::new();
    }
}

impl AnswerClaim {
    pub fn plugin(&self) -> &str {
        &self.request.key.0
    }

    pub fn surface(&self) -> &Surface {
        &self.request.key.1
    }

    pub fn choice(&self) -> &AnswerChoice {
        &self.request.choice
    }

    pub fn content(&self, board: &Board) -> Option<Arc<RawValue>> {
        let table = lock(&board.0);
        let item = table.all.get(&self.request.key)?;
        self.matches(item).then(|| Arc::clone(&item.content))
    }

    fn matches(&self, item: &Stored) -> bool {
        item.available(self.request.revision)
            && item.pending.ptr_eq(&Arc::downgrade(&self.token))
            && item.answer_owner.ptr_eq(&self.owner)
    }

    pub fn admission<'a>(&'a self, board: &'a Board) -> Option<Admission<'a>> {
        let table = lock(&board.0);
        if matches!(self.choice(), AnswerChoice::Pressed(_)) && self.token.closed_as_acted.get().is_some() {
            return Some(Admission { table, key: None });
        }
        let key = &self.request.key;
        self.matches(table.all.get(key)?).then_some(Admission { table, key: Some(key) })
    }
}

impl Stored {
    fn placed(&self, plugin: &Arc<str>, surface: &Surface) -> Placed {
        Placed {
            plugin: Arc::clone(plugin),
            surface: surface.clone(),
            content: Arc::clone(&self.content),
            revision: self.revision,
            by_user: self.by_user,
        }
    }

    fn available(&self, revision: u64) -> bool {
        self.revision == revision && !self.acted && self.delivery != Some(DeliveryState::Unavailable)
    }
}

pub(crate) fn is_request(banner: &view::Banner) -> bool {
    (banner.level == view::Level::Urgent && banner.content.is_some())
        || banner.buttons.iter().any(|button| !button.seal.is_empty())
}

pub(crate) fn button_action(button: view::Button) -> Option<(Action, String)> {
    (!button.disabled && !button.busy && !button.on.is_empty()).then_some((button.on, button.seal))
}

fn banner_presses(surface: &Surface, content: &RawValue) -> (Box<[(Action, String)]>, bool) {
    if surface.point != Point::Banner || content.get().len() > view::BYTE_LIMIT {
        return Default::default();
    }
    let Ok(banner) = serde_json::from_str::<view::Banner>(content.get()) else { return Default::default() };
    let body = !banner.on.is_empty() && !is_request(&banner);
    let presses = banner.buttons.into_iter().filter_map(button_action)
        .chain(body.then_some((banner.on, String::new())))
        .collect();
    (presses, banner.content.is_some())
}

impl AnswerTicket {
    pub(crate) fn new(shared: &Arc<Shared>, plugin: &str, id: &str, revision: u64, index: usize) -> Self {
        Self::with_choice(shared, plugin, id, revision, AnswerChoice::Button(index))
    }

    fn with_choice(shared: &Arc<Shared>, plugin: &str, id: &str, revision: u64, choice: AnswerChoice) -> Self {
        Self(Arc::new(Submission {
            shared: Arc::downgrade(shared),
            key: (Arc::from(plugin), Surface::new(Point::Banner, id)),
            revision,
            choice,
            receipt: OnceLock::new(),
        }))
    }

    pub fn submit(&self) {
        let pressed = Instant::now();
        let (reply, receipt) = watch::channel(AnswerOutcome::Unknown);
        if self.0.receipt.set(receipt).is_err() {
            return;
        }
        let Some(shared) = self.0.shared.upgrade() else {
            reply.send_replace(AnswerOutcome::NotQueued);
            return;
        };
        match self.reserve(&shared.board, pressed) {
            Ok(claim) => {
                let pending = PendingAnswer { claim: Some(claim), reply };
                shared.send_answer(&self.0.key.0, pending);
            }
            Err(outcome) => {
                reply.send_replace(outcome);
            }
        }
    }

    fn reserve(&self, board: &Board, pressed: Instant) -> Result<AnswerClaim, AnswerOutcome> {
        use AnswerOutcome::{NotQueued, Stale};
        let mut table = board.0.try_lock().map_err(|_| NotQueued)?;
        let item = table.all.get_mut(&self.0.key).ok_or(Stale)?;
        if !item.available(self.0.revision) || item.answer_owner.strong_count() == 0 {
            return Err(Stale);
        }
        if let AnswerChoice::Pressed(press) = &self.0.choice && !item.presses.contains(press) {
            return Err(Stale);
        }
        if item.pending.strong_count() != 0 {
            return Err(NotQueued);
        }
        let token = Arc::new(Reservation::default());
        item.pending = Arc::downgrade(&token);
        Ok(AnswerClaim {
            request: Arc::clone(&self.0),
            token,
            owner: item.answer_owner.clone(),
            pressed,
        })
    }

    pub fn outcome(&self) -> AnswerOutcome {
        self.0.receipt.get().map_or(AnswerOutcome::Unknown, |reply| *reply.borrow())
    }

    pub async fn wait(&self) -> AnswerOutcome {
        let Some(mut receipt) = self.0.receipt.get().cloned() else {
            return AnswerOutcome::Unknown;
        };
        if *receipt.borrow_and_update() == AnswerOutcome::Unknown {
            let _ = receipt.changed().await;
        }
        *receipt.borrow()
    }
}

pub const fn most(point: Point) -> usize {
    match point {
        Point::Header | Point::Center | Point::Hover | Point::Tray => 1,
        Point::IslandPage | Point::Collapsed | Point::Line | Point::Onboarding => 2,
        Point::SideDock | Point::Settings => 4,
        Point::Widget | Point::Window => 8,
        Point::Banner => 50,
        _ => 0,
    }
}

impl Board {
    pub fn put(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
        by_user: bool,
    ) -> Result<Option<u64>, (u64, String)> {
        self.put_from(plugin, surface, content, run, by_user, Weak::new())
    }

    pub fn put_from(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
        by_user: bool,
        answer_owner: Weak<Package>,
    ) -> Result<Option<u64>, (u64, String)> {
        self.store(plugin, surface, content, run, by_user, Publisher { answer_owner, ..Default::default() })
    }

    fn store(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
        by_user: bool,
        Publisher { answer_owner, line, accepting }: Publisher<'_>,
    ) -> Result<Option<u64>, (u64, String)> {
        let (presses, has_body) = banner_presses(surface, &content);
        let recipient = self.banner_recipient(plugin, surface, &answer_owner);
        let trail = (surface.point == Point::Collapsed).then(|| trail_stamp::decode(&content));
        let mut table = lock(&self.0);
        let key = (Arc::clone(plugin), surface.clone());
        if surface.point == Point::Banner && !by_user
            && let Some(stored) = table.all.get(&key)
            && stored.run == run && stored.answer_owner.ptr_eq(&answer_owner)
            && !stored.by_user && stored.content.get() == content.get()
        {
            return Ok(None);
        }
        table.revision += 1;
        let revision = table.revision;
        if table.notices.contains_key(&key) {
            return Err((revision, "this notification is already on the system".into()));
        }
        let expired = if let Some(decoded) = &trail {
            table.before_trail(&key, decoded, revision)?
        } else {
            Vec::new()
        };
        if !table.all.contains_key(&key) {
            let there = table
                .all
                .keys()
                .filter(|(owner, other)| owner == plugin && other.point == surface.point)
                .count();
            let most = most(surface.point);
            if there >= most && !accepting.is_some_and(|lines| lines.make_room(&mut table, &key, run)) {
                return Err((revision, format!(
                    "{} takes {most} at most, so {} is left out",
                    surface.point.name(),
                    surface.id
                )));
            }
        }
        let trail = trail.map(|post| table.place_trail(&key, post));
        table.lines.published(plugin, surface);
        let before = table.all.insert(
            key,
            Stored {
                delivery: None,
                acted: false,
                pending: Weak::new(),
                answer_owner,
                recipient,
                has_body,
                line,
                presses,
                trail,
                content,
                revision,
                run,
                by_user,
            },
        );
        drop(table);
        self.notify_expired(plugin, expired);
        Ok(before.filter(|stored| stored.delivery.is_none()).map(|stored| stored.revision))
    }

    fn retire_banner(&self, plugin: &str, id: &str, revision: u64) -> Option<Stored> {
        self.close_banner(plugin, id, revision, false)
    }

    fn close_banner(&self, plugin: &str, id: &str, revision: u64, acted: bool) -> Option<Stored> {
        let key = (Arc::<str>::from(plugin), Surface::new(Point::Banner, id));
        let mut table = lock(&self.0);
        let item = table.all.get(&key)?;
        if item.revision != revision {
            return None;
        }
        if acted && item.available(revision) && let Some(token) = item.pending.upgrade() {
            let _ = token.closed_as_acted.set(());
        }
        table.all.remove(&key)
    }

    pub fn remove(&self, plugin: &Arc<str>, surface: &Surface) -> Option<(u64, bool)> {
        let mut table = lock(&self.0);
        table.lines.revoke(plugin, surface);
        let item = table.all.remove(&(Arc::clone(plugin), surface.clone()))?;
        table.trail_removed(plugin, surface);
        Some((item.revision, item.delivery.is_some()))
    }

    pub fn holds(&self, plugin: &str) -> bool {
        let table = lock(&self.0);
        let now = Instant::now();
        table.all.iter().any(|((owner, _), item)| **owner == *plugin && !item.trail_expired(now))
    }

    pub fn still(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: &RawValue,
        run: u64,
        package: Option<&Arc<Package>>,
    ) -> bool {
        let mut table = lock(&self.0);
        let there = table.all.get_mut(&(Arc::clone(plugin), surface.clone()));
        let same = there.filter(|stored| {
            stored.trail_time().is_none()
                && stored.content.get() == content.get()
                && ((!stored.has_body && stored.presses.is_empty())
                    || package.is_some_and(|now| stored.answer_owner.ptr_eq(&Arc::downgrade(now))))
        });
        same.map(|stored| stored.run = run).is_some()
    }

    pub fn drop_older(
        &self,
        plugin: &str,
        run: u64,
        keep: &dyn Fn(&Surface) -> bool,
    ) -> Vec<Surface> {
        self.drop_older_unless(plugin, run, |surface, _| keep(surface))
    }

    fn drop_older_unless(
        &self,
        plugin: &str,
        run: u64,
        keep: impl Fn(&Surface, &Stored) -> bool,
    ) -> Vec<Surface> {
        let mut gone = Vec::new();
        let mut table = lock(&self.0);
        table.all.retain(|(owner, surface), stored| {
            let stays = **owner != *plugin || stored.run >= run || keep(surface, stored);
            if !stays {
                gone.push(surface.clone());
            }
            stays
        });
        for surface in &gone {
            table.trail_removed(plugin, surface);
        }
        gone
    }

    pub fn at(&self, point: Point) -> Vec<Placed> {
        let table = lock(&self.0);
        let now = Instant::now();
        let here = table
            .all
            .iter()
            .filter(|((_, surface), item)| surface.point == point && !item.trail_expired(now));
        here.map(|((plugin, surface), stored)| stored.placed(plugin, surface)).collect()
    }
}

impl Kernel {
    pub fn reserve_notification(&self, plugin: &str, id: &str, seq: u64) -> bool {
        let mut table = lock(&self.0.board.0);
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        if table.all.contains_key(&key) || table.notices.contains_key(&key) {
            return false;
        }
        table.notices.insert(key, seq);
        true
    }

    pub fn release_notification(&self, plugin: &str, id: &str, seq: u64) {
        let mut table = lock(&self.0.board.0);
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        if table.notices.get(&key) == Some(&seq) {
            table.notices.remove(&key);
        }
    }

    pub fn banner_revision(&self, plugin: &str, id: &str) -> Option<u64> {
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        lock(&self.0.board.0).all.get(&key).map(|item| item.revision)
    }

    pub fn banner_delivery(&self, plugin: &str, id: &str, revision: u64, state: DeliveryState) {
        self.record_delivery(plugin, id, revision, state, false);
    }

    pub fn banner_failed(&self, plugin: &str, id: &str, revision: u64) {
        self.record_delivery(plugin, id, revision, DeliveryState::Unavailable, true);
    }

    fn record_delivery(&self, plugin: &str, id: &str, revision: u64, state: DeliveryState, retryable: bool) {
        let surface = Surface::new(Point::Banner, id);
        let key = (Arc::from(plugin), surface.clone());
        let mut table = lock(&self.0.board.0);
        let Some(item) = table.all.get_mut(&key) else { return };
        if item.revision != revision || item.delivery == Some(state)
            || matches!(item.delivery, Some(DeliveryState::Shown | DeliveryState::Unavailable))
        {
            return;
        }
        item.delivery = Some(state);
        if state == DeliveryState::Unavailable && !retryable {
            table.all.remove(&key);
        }
        drop(table);
        self.0.send(plugin, Msg::Delivery { surface, revision, state });
    }

    pub fn press_banner(&self, plugin: &str, id: &str, revision: u64, action: Action, seal: String) -> AnswerTicket {
        let choice = AnswerChoice::Pressed((action, seal));
        let ticket = AnswerTicket::with_choice(&self.0, plugin, id, revision, choice);
        ticket.submit();
        ticket
    }

    pub fn take_banner_action(&self, plugin: &str, id: &str, revision: u64) -> bool {
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        let mut table = lock(&self.0.board.0);
        let Some(item) = table.all.get_mut(&key) else { return false };
        if !item.available(revision) || item.pending.strong_count() != 0 {
            return false;
        }
        item.acted = true;
        true
    }

    pub fn finish_banner(&self, plugin: &str, id: &str, revision: u64, why: Closed) {
        let Some(removed) = self.0.board.close_banner(plugin, id, revision, why == Closed::Acted) else { return };
        removed.notify_close(&self.0, plugin, id, why);
    }

    pub fn retire_banner(&self, plugin: &str, id: &str, revision: u64) {
        drop(self.0.board.retire_banner(plugin, id, revision));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnswerOutcome::*, Patience, Status, Why, fake::{self, World}};
    use fuyu_api::{Inbound, Outbound, raw};

    const ID: &str = "@sample/paper";
    const POINTS: &str = r#"points = [
        { kind = "island.banner/v2", id = "fold", title = { zh = "折纸", en = "Fold" } },
        { kind = "island.banner/v2", id = "keep", title = { zh = "留存", en = "Keep" } },
    ]"#;

    fn cards(ids: &'static [&'static str]) -> fake::Act {
        fake::plain(&[], move |message, out| {
            if matches!(message, Inbound::Start(_)) {
                let card = view::Banner::new().with_title("纸船".into())
                    .with_buttons(vec![view::button("蓝").on("blue").seals("paper")]);
                for id in ids {
                    out.said.push(Outbound::Put {
                        surface: Surface::new(Point::Banner, *id), content: raw(&card).unwrap(),
                    });
                }
            }
            Ok(())
        })
    }

    fn press(k: &Kernel, id: &str, revision: u64) -> AnswerTicket {
        k.press_banner(ID, id, revision, Action::of(&"blue"), "paper".into())
    }

    fn answers(world: &World) -> Vec<String> {
        lock(&world.fakes.heard).iter().filter_map(|(_, data)| {
            match serde_json::from_str::<Inbound>(data).unwrap() {
                Inbound::Act { surface, act, .. } if act.action == Action::of(&"blue") => Some(surface.id),
                _ => None,
            }
        }).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn an_identical_repost_gets_its_own_press_but_an_inherited_card_cannot_be_answered() {
        for node in [false, true] {
            let world = World::new();
            world.fakes.script("a", || cards(&["fold", "keep"]));
            world.fakes.script("b", || cards(&["fold"]));
            world.install(ID, "a", POINTS).await;
            world.up(ID).await;
            let k = &world.kernel;
            let old = k.banner_revision(ID, "fold").unwrap();
            let kept = k.banner_revision(ID, "keep").unwrap();
            let package = lock(&k.0.book).packages[ID].clone();
            if node {
                world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
                let folder = world.package(ID, "1.0.0", "b", &format!("runtime = \"node\"\n{POINTS}"));
                std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
                k.install(folder, false, Patience::User).await.unwrap();
            } else {
                world.install(ID, "b", POINTS).await;
            }
            world.up(ID).await;
            let fresh = k.banner_revision(ID, "fold").unwrap();
            assert_ne!(old, fresh);
            assert_eq!(k.banner_revision(ID, "keep"), Some(kept));
            assert_eq!(press(k, "keep", kept).wait().await, Stale);
            drop(package);
            assert_eq!(press(k, "fold", old).outcome(), Stale);
            k.finish_banner(ID, "fold", old, Closed::Acted);
            k.banner_delivery(ID, "fold", fresh, DeliveryState::Shown);
            let answer = press(k, "fold", fresh);
            k.finish_banner(ID, "fold", fresh, Closed::Acted);
            assert_eq!(answer.wait().await, Queued);
            world.until(|w| !answers(w).is_empty()).await;
            assert_eq!(answers(&world), ["fold"]);
            let snapshot = k.snapshots(ID).remove(0);
            k.go_back_to(ID, &snapshot.name).await.unwrap();
            assert_eq!(press(k, "keep", kept).outcome(), Stale);
            assert_eq!(answers(&world), ["fold"]);
            k.close().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_aborted_trial_and_idle_wake_preserve_the_owner_but_off_and_reinstall_do_not() {
        let world = World::new();
        let k = &world.kernel;
        world.fakes.script("a", || cards(&["fold", "keep"]));
        world.install(ID, "a", POINTS).await;
        world.up(ID).await;
        let old = k.banner_revision(ID, "fold").unwrap();
        let kept = k.banner_revision(ID, "keep").unwrap();
        world.fakes.script("a", fake::quiet);
        world.fakes.script("broken", || Box::new(|_, _| fake::crash()));
        let folder = world.package(ID, "1.0.0", "broken", POINTS);
        assert!(k.install(folder, false, Patience::User).await.is_err());
        world.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
        let ticket = press(k, "fold", old);
        k.finish_banner(ID, "fold", old, Closed::Acted);
        assert_eq!(ticket.wait().await, Queued);
        world.until(|w| !answers(w).is_empty()).await;
        k.turn_off(ID, Why::User).await.unwrap();
        assert_eq!(press(k, "keep", kept).outcome(), Stale);
        k.uninstall(ID, false).await.unwrap();
        world.fakes.script("a", || cards(&["keep"]));
        world.install(ID, "a", POINTS).await;
        world.up(ID).await;
        assert_eq!(press(k, "keep", kept).outcome(), Stale);
        let fresh = k.banner_revision(ID, "keep").unwrap();
        let choice = k.answer_ticket(ID, "keep", fresh, 0);
        choice.submit();
        assert_eq!(choice.wait().await, Queued);
        assert_eq!(press(k, "keep", fresh).outcome(), Stale);
        world.until(|w| answers(w).len() == 2).await;
        assert_eq!(answers(&world), ["fold", "keep"]);
        k.close().await;
    }

    #[test]
    fn a_repeated_banner_keeps_its_revision_and_a_late_close_cannot_remove_an_edit() {
        let board = Board::default();
        let plugin: Arc<str> = "demo".into();
        let at = Surface::new(Point::Banner, "inbox");
        let put = |title: &str| {
            let body = serde_json::value::to_raw_value(title).unwrap();
            let replaced = board.put(&plugin, &at, body.into(), 1, false).unwrap();
            (board.at(Point::Banner)[0].revision, replaced)
        };
        let (before, _) = put("one");
        assert_eq!(put("one"), (before, None));
        let (after, replaced) = put("two");
        assert_eq!(replaced, Some(before));
        assert!(board.retire_banner(&plugin, &at.id, before).is_none());
        assert_eq!(board.at(Point::Banner)[0].revision, after);
        assert!(board.retire_banner(&plugin, &at.id, after).is_some());
        assert!(board.at(Point::Banner).is_empty());
    }
}
