use std::sync::{Arc, Mutex, mpsc};

use crate::{
    AtLogin::{self, Blocked, Elsewhere, Off, On},
    LoginItem, LoginOutcome::*, LoginSaves, tests::lock,
};

type Hook = Box<dyn FnOnce(&Item) + Send>;

#[derive(Default)]
struct Item {
    value: Mutex<Option<AtLogin>>,
    writes: Mutex<Vec<bool>>,
    reading: Mutex<Option<Hook>>,
    writing: Mutex<Option<Hook>>,
    error: Mutex<Option<String>>,
}

impl LoginItem for Item {
    fn now(&self) -> Option<AtLogin> {
        let hook = lock(&self.reading).take();
        if let Some(hook) = hook {
            hook(self);
        }
        *lock(&self.value)
    }

    fn set(&self, on: bool) -> Result<(), String> {
        lock(&self.writes).push(on);
        *lock(&self.value) = Some(if on { On } else { Off });
        let hook = lock(&self.writing).take();
        if let Some(hook) = hook {
            hook(self);
        }
        lock(&self.error).take().map_or(Ok(()), Err)
    }
}

fn setup(value: Option<AtLogin>) -> (Arc<LoginSaves>, Arc<Item>) {
    let item = Arc::new(Item { value: Mutex::new(value), ..Item::default() });
    (Arc::new(LoginSaves::new(item.clone())), item)
}

#[test]
fn a_late_enable_cannot_undo_a_newer_disable_even_if_it_was_already_off() {
    for (initial, result, writes) in [(On, Saved, vec![false]), (Off, Unchanged, vec![])] {
        let (saves, item) = setup(Some(initial));
        let older = saves.begin(Off, true);
        let newer = saves.begin(On, false);
        let off = saves.save(&newer);
        assert_eq!((&off.request, off.result, off.now), (&newer, result, Some(Off)));
        let late = saves.save(&older);
        assert_eq!((&late.request, &late.result, late.now), (&older, &Superseded, Some(Off)));
        assert!(!saves.take(&late));
        assert_eq!(*lock(&item.writes), writes);
    }
}

#[test]
fn a_new_click_during_the_first_read_stops_the_old_write() {
    let (saves, item) = setup(Some(Off));
    let old = saves.begin(Off, true);
    let other = saves.clone();
    let (send, receive) = mpsc::channel();
    *lock(&item.reading) = Some(Box::new(move |_| send.send(other.begin(On, false)).unwrap()));
    assert_eq!(saves.save(&old).result, Superseded);
    assert_eq!(saves.save(&receive.try_recv().unwrap()).result, Unchanged);
    assert!(lock(&item.writes).is_empty());
}

#[test]
fn a_queued_target_is_not_a_confirmed_value_for_the_next_click() {
    let (saves, item) = setup(Some(Off));
    let enable = saves.begin(Off, true);
    let cancel = saves.begin_after(&enable, false).unwrap();
    *lock(&item.value) = Some(On);
    let reply = saves.save(&cancel);
    assert_eq!((reply.result, reply.now), (Changed, Some(On)));
    assert_eq!(saves.save(&enable).result, Superseded);
    assert!(lock(&item.writes).is_empty());
}

#[test]
fn a_reversal_rechecks_the_system_even_after_a_confirmed_write() {
    for (later, outcome) in [(Some(Off), Unchanged), (Some(Blocked), Changed), (Some(Elsewhere), Changed), (None, Unread)] {
        let (saves, item) = setup(Some(Off));
        let enabled = saves.save(&saves.begin(Off, true));
        assert_eq!(enabled.result, Saved);
        let disable = saves.begin_after(&enabled.request, false).unwrap();
        assert!(!saves.take(&enabled));
        *lock(&item.value) = later;
        let reply = saves.save(&disable);
        assert_eq!((&reply.result, reply.now), (&outcome, later));
        assert!(saves.take(&reply));
        assert_eq!(*lock(&item.writes), [true]);
    }
}

#[test]
fn replacing_the_login_service_invalidates_the_whole_chain() {
    let (saves, old) = setup(Some(Off));
    let replacement = Arc::new(Item { value: Mutex::new(Some(On)), ..Item::default() });
    let enabled = saves.save(&saves.begin(Off, true));
    let cancel = saves.begin_after(&enabled.request, false).unwrap();
    saves.install(replacement.clone());
    assert!(saves.begin_after(&cancel, true).is_none());
    assert!(!saves.take(&enabled));
    assert_eq!(saves.save(&cancel).result, Superseded);
    assert_eq!(*lock(&old.writes), [true]);
    assert_eq!(*lock(&replacement.value), Some(On));
    assert!(lock(&replacement.writes).is_empty());
}

#[test]
fn only_a_confirmed_overlapping_write_can_move_the_original_for_an_ordinary_click() {
    for (read_back, later, strict, error, result) in [
        (On, On, false, None, Saved),
        (On, On, true, None, Changed),
        (On, On, false, Some("denied"), Changed),
        (On, Elsewhere, false, None, Changed),
        (Blocked, Blocked, false, None, Changed),
        (Elsewhere, Elsewhere, false, None, Changed),
    ] {
        let (saves, item) = setup(Some(Off));
        let old = saves.begin(Off, true);
        *lock(&item.error) = error.map(String::from);
        let other = saves.clone();
        let (send, receive) = mpsc::channel();
        *lock(&item.writing) = Some(Box::new(move |item| {
            let next = if strict { other.begin_checked(Off, false) } else { other.begin(Off, false) };
            send.send(next).unwrap();
            *lock(&item.value) = Some(read_back);
        }));
        let first = saves.save(&old);
        assert_eq!((first.result, first.now), (Superseded, Some(read_back)));
        *lock(&item.value) = Some(later);
        let last = saves.save(&receive.try_recv().unwrap());
        assert_eq!(last.result, result);
        if result == Saved {
            assert_eq!(last.now, Some(Off));
            assert_eq!(*lock(&item.writes), [true, false]);
        } else {
            assert_eq!(last.now, Some(later));
            assert_eq!(*lock(&item.writes), [true]);
        }
    }
}

#[test]
fn another_desk_or_a_reopened_window_cannot_replay_a_save_or_receipt() {
    let (saves, item) = setup(Some(Off));
    let (other, untouched) = setup(Some(Off));
    let independent = other.begin(Off, true);
    let window = saves.clone();
    let request = window.begin(Off, true);
    let receipt = window.save(&request);
    drop(window);
    assert!(!other.is_current(&request));
    assert!(other.begin_after(&request, false).is_none());
    assert_eq!(other.save(&request).result, Superseded);
    assert!(other.is_current(&independent));
    assert!(!other.take(&receipt));
    assert!(lock(&untouched.writes).is_empty());
    assert!(saves.begin_after(&request, true).is_none());
    assert!(saves.take(&receipt));
    assert!(saves.begin_after(&request, false).is_none());
    *lock(&item.value) = Some(Off);
    let again = saves.save(&request);
    assert!(!saves.take(&again));
    assert_eq!(saves.now(), Some(Off));
    let next = saves.begin(Off, true);
    assert!(!saves.is_current(&receipt.request));
    assert!(saves.is_current(&next));
    assert_eq!(*lock(&item.writes), [true]);
}

#[test]
fn a_delayed_success_is_stale_as_soon_as_the_next_click_is_accepted() {
    let (saves, item) = setup(Some(Elsewhere));
    let saved = saves.save(&saves.begin(Elsewhere, true));
    assert_eq!(saved.result, Saved);
    let next = saves.begin(On, false);
    assert!(!saves.take(&saved));
    assert_eq!(saves.save(&saved.request).result, Superseded);
    assert!(saves.is_current(&next));
    assert_eq!(*lock(&item.writes), [true]);
}

#[test]
fn unread_or_changed_values_are_never_assumed_off() {
    for (value, result) in [(None, Unread), (Some(Blocked), Changed), (Some(Elsewhere), Changed)] {
        let (saves, item) = setup(value);
        let reply = saves.save(&saves.begin(On, false));
        assert_eq!((reply.result, reply.now), (result, value));
        assert!(lock(&item.writes).is_empty());
    }
    let (saves, item) = setup(Some(Off));
    assert_eq!(saves.save(&saves.begin_checked(On, false)).result, Changed);
    assert!(lock(&item.writes).is_empty());
}

#[test]
fn approval_failure_and_missing_readback_preserve_what_the_system_reported() {
    for (after, error, result) in [
        (Some(Blocked), None, Pending),
        (Some(Blocked), Some("denied"), Failed("denied".into())),
        (None, None, Unread),
        (Some(Elsewhere), None, Changed),
        (Some(On), None, Saved),
    ] {
        let (saves, item) = setup(Some(Blocked));
        *lock(&item.error) = error.map(String::from);
        *lock(&item.writing) = Some(Box::new(move |item| *lock(&item.value) = after));
        let reply = saves.save(&saves.begin(Blocked, true));
        assert_eq!((reply.result, reply.now), (result, after));
        assert_eq!(*lock(&item.writes), [true]);
    }
}
