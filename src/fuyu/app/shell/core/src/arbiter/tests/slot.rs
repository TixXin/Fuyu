use crate::arbiter::{
    lane::{Lane, Tie},
    slot::Slot,
};

fn winner(slot: &Slot<&'static str>, order: &[&str], now: f64) -> Option<&'static str> {
    let order: Vec<String> = order.iter().map(|plugin| (*plugin).to_owned()).collect();
    slot.winner(&order, |_, lane| lane, now)
        .map(|(_, value)| *value)
}

#[test]
fn the_higher_lane_wins_and_then_the_users_order() {
    let mut slot = Slot::new(Tie::NewestFirst);
    slot.put("music", Lane::Ongoing, "song", None, 0.0);
    slot.put("agent", Lane::NeedsYou, "question", None, 1.0);
    slot.put("weather", Lane::Ambient, "rain", None, 2.0);
    assert_eq!(winner(&slot, &["weather", "music"], 3.0), Some("question"));
    slot.clear("agent");
    slot.put("timer", Lane::Ongoing, "countdown", None, 4.0);
    assert_eq!(winner(&slot, &["music"], 5.0), Some("song"));
    assert_eq!(winner(&slot, &["timer", "music"], 5.0), Some("countdown"));
}

#[test]
fn what_rotates_shows_the_newest_and_what_stays_keeps_its_place() {
    for (tie, expected) in [(Tie::NewestFirst, "b2"), (Tie::FirstStays, "a")] {
        let mut slot = Slot::new(tie);
        slot.put("a", Lane::Ongoing, "a", None, 0.0);
        slot.put("b", Lane::Ongoing, "b1", None, 1.0);
        slot.put("b", Lane::Ongoing, "b2", None, 2.0);
        assert_eq!(winner(&slot, &[], 3.0), Some(expected));
    }
}

#[test]
fn refreshing_keeps_the_claim_and_a_new_claim_goes_to_the_back() {
    let mut slot = Slot::new(Tie::FirstStays);
    slot.put("a", Lane::Ongoing, "a1", None, 0.0);
    slot.put("b", Lane::Ongoing, "b", None, 1.0);
    slot.put("a", Lane::Ongoing, "a2", None, 2.0);
    assert_eq!(winner(&slot, &[], 3.0), Some("a2"));
    slot.clear("a");
    slot.put("a", Lane::Ongoing, "a3", None, 4.0);
    assert_eq!(winner(&slot, &[], 5.0), Some("b"));
}

#[test]
fn what_ran_out_is_gone() {
    let mut slot = Slot::new(Tie::NewestFirst);
    slot.put("a", Lane::Ongoing, "a", Some(1_000.0), 0.0);
    slot.put("b", Lane::Ambient, "b", None, 0.0);
    assert_eq!(slot.next_due(), Some(1_000.0));
    assert_eq!(winner(&slot, &[], 999.0), Some("a"));
    assert_eq!(winner(&slot, &[], 1_000.0), Some("b"));
    slot.sweep(1_000.0);
    assert_eq!(slot.next_due(), None);
}

#[test]
fn a_demoted_plugin_falls_behind_the_others() {
    let mut slot = Slot::new(Tie::NewestFirst);
    slot.put("loud", Lane::NeedsYou, "loud", None, 0.0);
    slot.put("calm", Lane::Ongoing, "calm", None, 0.0);
    let demoted = |plugin: &str, lane| {
        if plugin == "loud" {
            Lane::Ambient
        } else {
            lane
        }
    };
    let winner = slot.winner(&[], demoted, 1.0);
    assert_eq!(winner, Some(("calm", &"calm")));
}
