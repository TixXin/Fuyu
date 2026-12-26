use crate::place::Area;

const FAR_DOWN: f64 = 3.0;

pub fn neighbours(spots: &[Area], from: usize, down: bool) -> Vec<usize> {
    let Some(here) = spots.get(from) else {
        return Vec::new();
    };
    let (x, y) = here.center();
    let away = |(at, spot): (usize, &Area)| {
        let (to_x, to_y) = spot.center();
        let step = if down { to_y - y } else { y - to_y };
        let next = at != from && step >= here.height.min(spot.height) / 2.0;
        next.then(|| (at, step * FAR_DOWN + (to_x - x).abs()))
    };
    let mut near: Vec<_> = spots.iter().enumerate().filter_map(away).collect();
    near.sort_by(|one, two| one.1.total_cmp(&two.1));
    if near.is_empty() {
        return vec![if down { 0 } else { spots.len() - 1 }];
    }
    near.into_iter().map(|(at, _)| at).collect()
}
