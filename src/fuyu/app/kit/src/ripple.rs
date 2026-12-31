pub const RINGS: usize = 3;
pub const LASTS_MS: f64 = 1_500.0;
pub const REACH: f32 = 18.0;
const RING_MS: f64 = 1_000.0;
const APART_MS: f64 = 250.0;
const BRIGHT: f64 = 0.9;

pub fn rings(elapsed_ms: f64) -> [Option<(f32, f32)>; RINGS] {
    std::array::from_fn(|ring| {
        let share = (elapsed_ms - APART_MS * ring as f64) / RING_MS;
        (0.0..1.0).contains(&share).then(|| {
            let spread = 1.0 - (1.0 - share).powi(2);
            ((spread * f64::from(REACH)) as f32, (BRIGHT * (1.0 - share)) as f32)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_rings_follow_each_other_and_all_are_gone_at_the_end() {
        assert_eq!(rings(0.0).iter().flatten().count(), 1);
        assert_eq!(rings(600.0).iter().flatten().count(), 3);
        assert!(rings(LASTS_MS).iter().all(Option::is_none));
        let spread = rings(600.0).map(|ring| ring.unwrap().0);
        assert!(spread[0] > spread[1] && spread[1] > spread[2] && spread[0] <= REACH);
    }
}
