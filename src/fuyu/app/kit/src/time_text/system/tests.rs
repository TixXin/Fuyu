use super::*;

#[test]
fn a_twelve_hour_pattern_is_told_from_a_day_long_one() {
    for pattern in ["h:mm a", "h:mm tt", "a h:mm", "K:mm a", "tt h:mm"] {
        assert!(twelve(pattern), "{pattern}");
    }
    for pattern in ["HH:mm", "H:mm", "k:mm", "H 'h' mm", "HH'h'mm", ""] {
        assert!(!twelve(pattern), "{pattern}");
    }
}
