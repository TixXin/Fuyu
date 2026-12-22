pub(crate) struct RateMatcher {
    step: f64,
    position: f64,
    last: Option<f32>,
}

impl RateMatcher {
    pub(crate) fn new(from: f64, to: f64) -> Self {
        Self { step: from / to, position: 0.0, last: None }
    }

    pub(crate) fn push(&mut self, chunk: &[f32]) -> Vec<f32> {
        if chunk.is_empty() || (self.step - 1.0).abs() < f64::EPSILON {
            return chunk.to_vec();
        }
        let before = self.last.unwrap_or(chunk[0]);
        let at = |index: f64| if index < 0.0 { before } else { chunk[(index as usize).min(chunk.len() - 1)] };
        let end = (chunk.len() - 1) as f64;
        let mut matched = Vec::with_capacity((chunk.len() as f64 / self.step) as usize + 1);
        while self.position <= end {
            let floor = self.position.floor();
            let part = (self.position - floor) as f32;
            matched.push(at(floor) * (1.0 - part) + at(floor + 1.0) * part);
            self.position += self.step;
        }
        self.position -= chunk.len() as f64;
        self.last = chunk.last().copied();
        matched
    }
}

#[cfg(test)]
mod tests {
    use super::RateMatcher;

    fn tone(rate: usize) -> Vec<f32> {
        (0..rate).map(|index| (index as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin()).collect()
    }

    #[test]
    fn a_second_of_sound_keeps_its_length_and_shape_across_chunks() {
        for (from, to) in [(24_000, 48_000), (16_000, 48_000), (48_000, 24_000), (44_100, 48_000)] {
            let mut matcher = RateMatcher::new(from as f64, to as f64);
            let matched: Vec<f32> = tone(from).chunks(1_023).flat_map(|chunk| matcher.push(chunk)).collect();
            assert!(matched.len().abs_diff(to) <= 3, "{from} to {to}: {} samples", matched.len());
            let furthest = matched.iter().zip(tone(to)).map(|(got, want)| (got - want).abs()).fold(0.0, f32::max);
            assert!(furthest < 0.02, "{from} to {to}: off by {furthest}");
        }
    }

    #[test]
    fn an_unchanged_rate_passes_the_sound_through() {
        assert_eq!(RateMatcher::new(48_000.0, 48_000.0).push(&[0.1, 0.2, 0.3]), [0.1, 0.2, 0.3]);
    }
}
