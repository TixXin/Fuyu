use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

use super::{alarm, banner, message, question, request};
use crate::arbiter::{
    attention::Cause,
    banner::{AWAY_NON_STAYING_MAX, Banner, Button, Closed, Room, Told},
    desk::{Desk, Reply, Wishes},
    lane::Lane,
    outlet::Errand,
};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick(&mut self, upper: usize) -> usize {
        (self.next() as usize) % upper
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fingerprint {
    title: String,
    body: String,
    buttons: Vec<Button>,
}

impl Fingerprint {
    fn of(banner: &Banner) -> Self {
        Self {
            title: banner.title.clone(),
            body: banner.body.clone(),
            buttons: banner.buttons.clone(),
        }
    }
}

fn only_seen_ones_expired(
    told: &[Told],
    confirmed: &BTreeMap<(String, String), Fingerprint>,
) -> usize {
    let expired = told.iter().filter_map(|told| match told {
        Told::Closed(banner, Closed::Expired) => Some(banner),
        _ => None,
    });
    expired
        .inspect(|banner| {
            let key = (banner.plugin.clone(), banner.id.clone());
            assert_eq!(
                confirmed.get(&key),
                Some(&Fingerprint::of(banner)),
                "{key:?} was closed as seen"
            );
        })
        .count()
}

#[test]
fn random_steps_never_drop_staying_reminders_repeat_toasts_or_close_unshown_ones() {
    let plugins = ["alpha", "beta", "gamma"];
    let wishes = Wishes {
        order: vec!["beta".to_owned(), "alpha".to_owned()],
        sources_on: plugins
            .iter()
            .map(|plugin| ((*plugin).to_owned(), "feed".to_owned()))
            .collect(),
        ..Wishes::default()
    };
    let mut desk = Desk::new(wishes, []);
    let mut rng = Rng(0xD2_2026_1224_CAFE);
    let mut now = 0.0_f64;

    let mut staying_reminders: BTreeSet<(String, String)> = BTreeSet::new();
    let mut os_hanging: BTreeSet<(String, String)> = BTreeSet::new();
    let mut os_more: Option<(usize, Vec<String>)> = None;
    let mut shown_stamps: BTreeMap<(String, String), Fingerprint> = BTreeMap::new();
    let mut touched_away: BTreeSet<(String, String)> = BTreeSet::new();
    let mut confirmed: BTreeMap<(String, String), Fingerprint> = BTreeMap::new();
    let mut refused: BTreeSet<(String, String)> = BTreeSet::new();
    let mut hid_on_purpose = false;
    let mut seen_enough = 0;
    let mut put_back = 0;

    let no_card_yet: RefCell<BTreeSet<(String, String)>> = RefCell::default();

    let note_closed = |told: &[Told],
                       staying: &mut BTreeSet<(String, String)>,
                       stamps: &mut BTreeMap<(String, String), Fingerprint>,
                       touched: &mut BTreeSet<(String, String)>| {
        for item in told {
            let (Told::Shown(banner) | Told::Closed(banner, _)) = item;
            let key = (banner.plugin.clone(), banner.id.clone());
            no_card_yet.borrow_mut().remove(&key);
            if let Told::Closed(closed, _) = item {
                let key = (closed.plugin.clone(), closed.id.clone());
                assert!(
                    !staying.contains(&key),
                    "unexpected loss of staying reminder {key:?}: {item:?}"
                );
                stamps.remove(&key);
                touched.remove(&key);
            }
        }
    };

    for step in 0..4_500_usize {
        now += (rng.pick(12) as f64) * 500.0;
        let choice = rng.pick(100);
        if choice < 38 {
            let plugin = plugins[rng.pick(plugins.len())];
            let id = format!("id-{}", rng.pick(18));
            let kind = rng.pick(6);
            let mut item = match kind {
                0 => request(plugin, &id),
                1 => Banner {
                    sealed: true,
                    ..question(plugin, &id)
                },
                2 => Banner {
                    lane: Lane::NeedsYou,
                    cause: Cause::Source("feed".to_owned()),
                    ..message(plugin, &id)
                },
                3 => question(plugin, &id),
                4 => Banner {
                    cause: Cause::Source("feed".to_owned()),
                    ..message(plugin, &id)
                },
                _ => {
                    if rng.pick(2) == 0 {
                        alarm(plugin, &id)
                    } else {
                        banner(plugin, &id)
                    }
                }
            };
            if rng.pick(3) == 0 {
                item.title = format!("{id}-v{step}");
            }
            if rng.pick(4) == 0 {
                item.body = format!("body-{}", rng.pick(5));
            }
            let cleaned = item.clone().cleaned();
            let key = (plugin.to_owned(), id);
            if !cleaned.stays() || !cleaned.travels() {
                staying_reminders.remove(&key);
            }
            let (reply, told) = desk.banner(item, now);
            note_closed(
                &told,
                &mut staying_reminders,
                &mut shown_stamps,
                &mut touched_away,
            );
            if matches!(reply, Reply::Shown | Reply::Queued { .. })
                && cleaned.stays()
                && cleaned.travels()
            {
                staying_reminders.insert(key);
            }
        } else if choice < 52 {
            let plugin = plugins[rng.pick(plugins.len())];
            let id = format!("id-{}", rng.pick(18));
            let key = (plugin.to_owned(), id.clone());
            staying_reminders.remove(&key);
            let told = match rng.pick(3) {
                0 => desk.act(plugin, &id, now),
                1 => desk.withdraw(plugin, &id, now),
                _ => desk.dismiss(plugin, &id, now),
            };
            note_closed(
                &told,
                &mut staying_reminders,
                &mut shown_stamps,
                &mut touched_away,
            );
            if rng.pick(5) == 0 {
                desk.restore(plugin);
            }
        } else if choice < 57 {
            let plugin = plugins[rng.pick(plugins.len())];
            staying_reminders.retain(|(p, _)| p != plugin);
            let told = desk.plugin_stopped(plugin, now);
            note_closed(
                &told,
                &mut staying_reminders,
                &mut shown_stamps,
                &mut touched_away,
            );
        } else if choice < 72 {
            let next_room = match rng.pick(3) {
                0 => Room::Open,
                1 => Room::Covered,
                _ => Room::Gone,
            };
            if (desk.room(), next_room) == (Room::Open, Room::Covered) {
                let nobody_saw = |key: &(String, String)| !confirmed.contains_key(key);
                for key in no_card_yet.take().into_iter().filter(nobody_saw) {
                    shown_stamps.remove(&key);
                }
            }
            match (desk.room(), next_room) {
                (_, Room::Open) => hid_on_purpose = false,
                (Room::Open, Room::Gone) => hid_on_purpose = true,
                _ => {}
            }
            let told = desk.set_room(next_room, now);
            if next_room == Room::Open {
                seen_enough += only_seen_ones_expired(&told, &confirmed);
            }
            note_closed(
                &told,
                &mut staying_reminders,
                &mut shown_stamps,
                &mut touched_away,
            );
        } else if choice < 84 {
            let quiet = rng.pick(2) == 0;
            let told = desk.set_quiet(quiet, now);
            if desk.room() == Room::Open {
                seen_enough += only_seen_ones_expired(&told, &confirmed);
            }
            note_closed(
                &told,
                &mut staying_reminders,
                &mut shown_stamps,
                &mut touched_away,
            );
        } else if choice < 92 {
            if let Some((plugin, id)) = os_hanging.iter().next().cloned() {
                os_hanging.remove(&(plugin.clone(), id.clone()));
                touched_away.insert((plugin.clone(), id.clone()));
                desk.toast_refused(&plugin, &id);
                refused.insert((plugin.clone(), id.clone()));
                confirmed.remove(&(plugin, id));
            }
        } else {
            if let Some(due) = desk.due_at()
                && due > now
            {
                now = due;
            }
            let told = desk.tick(now);
            note_closed(
                &told,
                &mut staying_reminders,
                &mut shown_stamps,
                &mut touched_away,
            );
        }

        confirmed.retain(|(plugin, id), _| desk.banners().position(plugin, id).is_some());
        refused.retain(|(plugin, id)| desk.banners().position(plugin, id).is_some());

        if rng.pick(5) != 0 {
            let errands = desk.errands(now);
            for errand in errands {
                match errand {
                    Errand::Show(shown) => {
                        assert!(shown.travels());
                        assert!(!desk.is_quiet() && desk.room() != Room::Open);
                        let key = (shown.plugin.clone(), shown.id.clone());
                        let fp = Fingerprint::of(&shown);
                        assert_ne!(
                            shown_stamps.get(&key),
                            Some(&fp),
                            "duplicate toast at step {step} for {key:?}"
                        );
                        shown_stamps.insert(key.clone(), fp.clone());
                        confirmed.remove(&key);
                        no_card_yet.borrow_mut().remove(&key);
                        if step % 3 != 0 {
                            desk.toast_shown(&key.0, &key.1);
                            confirmed.insert(key.clone(), fp);
                        }
                        touched_away.insert(key.clone());
                        os_hanging.insert(key);
                    }
                    Errand::PutBack(again) => {
                        assert!(!desk.is_quiet() && desk.room() != Room::Open);
                        let key = (again.plugin.clone(), again.id.clone());
                        assert_eq!(shown_stamps.get(&key), Some(&Fingerprint::of(&again)));
                        assert!(!refused.contains(&key));
                        no_card_yet.borrow_mut().remove(&key);
                        touched_away.insert(key.clone());
                        assert!(os_hanging.insert(key), "put back twice at step {step}");
                        put_back += 1;
                    }
                    Errand::More { count, titles } => {
                        assert!(!desk.is_quiet() && desk.room() != Room::Open);
                        assert!(count > 0 && count == titles.len());
                        let folded = staying_reminders.iter().filter(|(plugin, id)| {
                            let banner = desk.banners().banner(plugin, id);
                            banner.is_some_and(|banner| titles.contains(&banner.title))
                        });
                        touched_away.extend(folded.cloned());
                        os_more = Some((count, titles));
                    }
                    Errand::Close { plugin, id } => {
                        assert!(
                            os_hanging.remove(&(plugin.clone(), id.clone())),
                            "closed toast that was not hanging at step {step}: ({plugin}, {id})"
                        );
                        let card = desk.banners().shown();
                        if desk.banners().position(&plugin, &id).is_some()
                            && desk.room() == Room::Open
                            && !desk.is_quiet()
                            && !card.is_some_and(|card| card.is(&plugin, &id))
                        {
                            no_card_yet.borrow_mut().insert((plugin, id));
                        }
                    }
                    Errand::CloseMore => {
                        assert!(
                            os_more.take().is_some(),
                            "closed More toast when none was hanging at step {step}"
                        );
                    }
                }
            }
            if !desk.is_quiet() && desk.room() == Room::Open {
                assert!(os_hanging.is_empty());
                assert!(os_more.is_none());
                touched_away.clone_from(&refused);
            }
            if desk.room() != Room::Open {
                for plugin in plugins {
                    assert!(desk.banners().non_staying_count(plugin) <= AWAY_NON_STAYING_MAX);
                }
                assert!(desk.banners().shown().is_none_or(|b| !b.travels()));
            }
            if desk.room() == Room::Gone {
                assert!(desk.banners().shown().is_none());
            }
            for (plugin, id) in &staying_reminders {
                assert!(
                    desk.banners().banner(plugin, id).is_some(),
                    "staying reminder ({plugin}, {id}) vanished at step {step}"
                );
                if !desk.is_quiet() {
                    match desk.room() {
                        Room::Open => assert!(desk.banners().shown().is_some()),
                        Room::Covered | Room::Gone => {
                            let sent_or_waiting = touched_away
                                .contains(&(plugin.clone(), id.clone()))
                                || hid_on_purpose
                                || desk.due_at().is_some();
                            assert!(
                                sent_or_waiting,
                                "staying reminder ({plugin}, {id}) neither sent nor waiting at step {step}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(seen_enough > 20 && put_back > 20, "{seen_enough} {put_back}");
}
