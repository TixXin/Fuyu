use std::collections::HashMap;

pub type Counters = HashMap<String, (u64, u64)>;

const U32_SPAN: u64 = 1 << 32;
const COUNTS_IN_32_BITS: bool = cfg!(target_os = "macos");
const NAMES_TELL_THE_KIND: bool = cfg!(target_os = "macos");
const MAC_NETWORK_CARDS: [&str; 3] = ["en", "awdl", "llw"];

pub fn counters(found: Vec<(String, u64, u64)>) -> Counters {
    counted(found, NAMES_TELL_THE_KIND)
}

fn counted(found: Vec<(String, u64, u64)>, names_tell_the_kind: bool) -> Counters {
    found
        .into_iter()
        .filter(|(name, _, _)| !names_tell_the_kind || is_a_network_card(name))
        .map(|(name, received, sent)| (name, (received, sent)))
        .collect()
}

fn is_a_network_card(name: &str) -> bool {
    MAC_NETWORK_CARDS
        .iter()
        .filter_map(|kind| name.strip_prefix(kind))
        .any(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
}

pub fn cpu_share(before: (u64, u64), after: (u64, u64)) -> Option<f32> {
    let busy = after.0.checked_sub(before.0)?;
    let total = after.1.checked_sub(before.1)?;
    (total > 0).then(|| (busy as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

fn wrapped(before: u64, after: u64) -> u64 {
    match (after + U32_SPAN).checked_sub(before) {
        Some(grown) if before < U32_SPAN && grown < U32_SPAN / 2 => grown,
        _ => 0,
    }
}

fn grew(before: (u64, u64), after: (u64, u64), counts_in_32_bits: bool) -> (u64, u64) {
    match (after.0.checked_sub(before.0), after.1.checked_sub(before.1)) {
        (Some(down), Some(up)) => (down, up),
        (None, Some(up)) if counts_in_32_bits => (wrapped(before.0, after.0), up),
        (Some(down), None) if counts_in_32_bits => (down, wrapped(before.1, after.1)),
        (down, up) => (down.unwrap_or(0), up.unwrap_or(0)),
    }
}

pub fn network_rate(before: &Counters, after: &Counters, seconds: f64) -> Option<(f64, f64)> {
    rate(before, after, seconds, COUNTS_IN_32_BITS)
}

fn rate(before: &Counters, after: &Counters, seconds: f64, counts_in_32_bits: bool) -> Option<(f64, f64)> {
    if seconds <= 0.0 {
        return None;
    }
    let (down, up) = after.iter().fold((0u64, 0u64), |(down, up), (name, &now)| match before.get(name) {
        Some(&was) => {
            let (received, sent) = grew(was, now, counts_in_32_bits);
            (down + received, up + sent)
        }
        None => (down, up),
    });
    Some((down as f64 / seconds, up as f64 / seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_share_is_busy_ticks_over_all_ticks_between_two_samples() {
        assert_eq!(cpu_share((100, 400), (150, 500)), Some(0.5));
        assert_eq!(cpu_share((100, 400), (100, 400)), None);
        assert_eq!(cpu_share((100, 400), (90, 500)), None);
    }

    #[test]
    fn network_rate_sums_interfaces_seen_twice_and_survives_a_32_bit_wrap() {
        let before = Counters::from([("en0".into(), (u64::from(u32::MAX) - 99, 1_000)), ("en1".into(), (5, 5))]);
        let after = Counters::from([("en0".into(), (100, 3_000)), ("utun3".into(), (9_999, 9_999))]);
        assert_eq!(rate(&before, &after, 2.0, true), Some((100.0, 1_000.0)));
        assert_eq!(rate(&before, &after, 2.0, false), Some((0.0, 1_000.0)));
        assert_eq!(network_rate(&before, &after, 0.0), None);
    }

    #[test]
    fn traffic_through_a_vpn_or_a_proxy_tunnel_counts_once_on_a_mac() {
        let seen = |amount: u64| {
            ["en0", "en4", "awdl0", "llw0", "utun1500", "ipsec0", "ppp0", "bridge0", "bridge100", "vmenet0", "vlan0", "bond0", "feth0", "ap1", "en", "enc0"]
                .map(|name| (name.to_string(), amount, amount))
                .to_vec()
        };
        assert_eq!(rate(&counted(seen(0), true), &counted(seen(100), true), 1.0, true), Some((400.0, 400.0)));
        let by_index = |amount: u64| counted(vec![("7".into(), amount, amount), ("12".into(), amount, amount)], false);
        assert_eq!(rate(&by_index(0), &by_index(100), 1.0, false), Some((200.0, 200.0)));
    }

    #[test]
    fn a_network_card_that_starts_counting_again_is_not_a_burst_of_traffic() {
        let before = Counters::from([("7".into(), (1_000_000_000, 50_000_000))]);
        let after = Counters::from([("7".into(), (2_000, 1_000))]);
        assert_eq!(network_rate(&before, &after, 1.0), Some((0.0, 0.0)));
    }

    #[test]
    fn a_card_that_starts_again_after_three_gigabytes_is_not_a_burst_either() {
        let before = Counters::from([("7".into(), (3_000_000_000, 2_500_000_000))]);
        let after = Counters::from([("7".into(), (2_000, 1_000))]);
        for counts_in_32_bits in [true, false] {
            assert_eq!(rate(&before, &after, 1.0, counts_in_32_bits), Some((0.0, 0.0)));
        }
    }

    #[test]
    fn a_64_bit_counter_that_went_back_counts_as_nothing() {
        let before = Counters::from([("7".into(), (U32_SPAN * 3, 0))]);
        let after = Counters::from([("7".into(), (10, 0))]);
        assert_eq!(network_rate(&before, &after, 1.0), Some((0.0, 0.0)));
    }
}
