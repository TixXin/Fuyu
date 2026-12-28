#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sun {
    pub high: f64,
    pub around: f64,
}

const LATITUDE: f64 = 35.0;

impl Sun {
    pub(crate) fn at(day_of_year: f64, hour: f64) -> Self {
        let tilt = (-23.44_f64).to_radians() * ((day_of_year + 10.0) * 360.0 / 365.0).to_radians().cos();
        let turn = ((hour - 12.0) * 15.0).to_radians();
        let north = LATITUDE.to_radians();
        let sine = north.sin().mul_add(tilt.sin(), north.cos() * tilt.cos() * turn.cos()).clamp(-1.0, 1.0);
        let high = sine.asin();
        let part = (tilt.sin() - sine * north.sin()) / (high.cos() * north.cos()).max(1e-6);
        let from_north = part.clamp(-1.0, 1.0).acos().to_degrees();
        Self { high: high.to_degrees(), around: if turn > 0.0 { 360.0 - from_north } else { from_north } }
    }

    fn apart(self, other: Self) -> f64 {
        let turn = (self.around - other.around).abs() % 360.0;
        (self.high - other.high).hypot(turn.min(360.0 - turn))
    }
}

pub(crate) fn nearest(now: Sun, frames: &[(usize, Sun)]) -> Option<usize> {
    frames.iter().min_by(|one, two| now.apart(one.1).total_cmp(&now.apart(two.1))).map(|(frame, _)| *frame)
}

pub(crate) fn latest(day_part: f64, frames: &[(usize, f64)]) -> Option<usize> {
    let since = |start: f64| (day_part - start).rem_euclid(1.0);
    frames.iter().min_by(|one, two| since(one.1).total_cmp(&since(two.1))).map(|(frame, _)| *frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISLAND: [(usize, Sun); 10] = [
        (0, Sun { high: 0.0, around: 270.0 }), (1, Sun { high: -25.0, around: 70.0 }), (2, Sun { high: -9.0, around: 80.0 }),
        (3, Sun { high: 0.0, around: 90.0 }), (4, Sun { high: 10.0, around: 100.0 }), (5, Sun { high: 25.0, around: 110.0 }),
        (5, Sun { high: 25.0, around: 250.0 }), (6, Sun { high: 10.0, around: 260.0 }), (7, Sun { high: -9.0, around: 280.0 }),
        (1, Sun { high: -25.0, around: 290.0 }),
    ];

    #[test]
    fn a_picture_for_the_sun_is_dark_at_night_and_bright_at_noon() {
        for day in [80.0, 172.0, 361.0] {
            for (hour, frame) in [(0.0, 1), (2.0, 1), (12.0, 5), (22.2, 1)] {
                assert_eq!(nearest(Sun::at(day, hour), &ISLAND), Some(frame), "{day} {hour}");
            }
        }
        assert_eq!(nearest(Sun::at(80.0, 12.0), &[]), None);
    }

    #[test]
    fn a_picture_for_the_clock_stays_until_the_next_one_starts() {
        let frames = [(0, 0.25), (1, 0.5), (2, 0.8)];
        assert_eq!([0.1, 0.25, 0.6, 0.9].map(|now| latest(now, &frames)), [Some(2), Some(0), Some(1), Some(2)]);
    }
}
