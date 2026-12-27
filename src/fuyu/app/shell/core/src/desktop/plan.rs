use super::{
    INSET,
    arrange::{carried, placed},
    cards::Cards,
    fit::usual,
    frame::{Canvas, Frame, grid},
    ground::{Ground, first, own, under},
};
use crate::board::size::WidgetSize;

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: String,
    pub ground: usize,
    pub frame: Frame,
}

fn inside_pixels(ground: &Ground, frame: Frame) -> Frame {
    let at = ground.pixels(&frame);
    let work = ground.work;
    let left = if at.right() > work.right() {
        f64::from(work.width - at.width) / ground.unit
    } else {
        frame.left
    };
    let top = if at.bottom() > work.bottom() {
        f64::from(work.height - at.height) / ground.unit
    } else {
        frame.top
    };
    frame.at(left, top)
}

pub fn plan(cards: &Cards, grounds: &[Ground]) -> Vec<Spot> {
    let Some(first) = first(grounds) else {
        return Vec::new();
    };
    let homes: Vec<_> = cards
        .items
        .iter()
        .map(|card| own(&card.home, grounds))
        .collect();
    let mut spots: Vec<Spot> = Vec::new();
    for guests in [false, true] {
        for (card, home) in cards.items.iter().zip(&homes) {
            let ground = home.unwrap_or(first);
            let replaced = !card.home.id.is_empty() && card.home.id != grounds[ground].id;
            if (home.is_none() || replaced) != guests || !card.frame.is_good() {
                continue;
            }
            let taken = on(&spots, ground, None);
            let frame = placed(card.frame, &taken, grounds[ground].canvas(), 0.0);
            spots.push(Spot {
                id: card.id.clone(),
                ground,
                frame: inside_pixels(&grounds[ground], frame),
            });
        }
    }
    spots
}

pub fn on(spots: &[Spot], ground: usize, but: Option<&str>) -> Vec<Frame> {
    spots
        .iter()
        .filter(|spot| spot.ground == ground && Some(spot.id.as_str()) != but)
        .map(|spot| spot.frame)
        .collect()
}

pub fn moving(mut wanted: Frame, taken: &[Frame], canvas: Canvas) -> Frame {
    if wanted.width > canvas.width {
        wanted.left = 0.0;
        wanted.width = canvas.width;
    }
    if wanted.height > canvas.height {
        wanted.top = 0.0;
        wanted.height = canvas.height;
    }
    carried(wanted, taken, canvas)
}

pub fn fresh(size: WidgetSize, taken: &[Frame], canvas: Canvas) -> Frame {
    let (width, height) = usual(size);
    let wanted = Frame::new(grid(canvas.width - width - INSET), INSET, width, height);
    placed(wanted, taken, canvas, super::GAP)
}

pub fn place_new(
    cards: &mut Cards,
    grounds: &[Ground],
    id: &str,
    size: WidgetSize,
    cursor: Option<(i32, i32)>,
) -> bool {
    let Some(card) = cards.get(id).filter(|card| !card.frame.is_good()) else {
        return false;
    };
    let here = || cursor.and_then(|(x, y)| under(grounds, x, y));
    let Some(at) = own(&card.home, grounds)
        .or_else(here)
        .or_else(|| first(grounds))
    else {
        return false;
    };
    let ground = &grounds[at];
    let taken = on(&plan(cards, grounds), at, None);
    let shown = fresh(size, &taken, ground.canvas());
    let (width, height) = usual(size);
    let saved = Frame::new(shown.left, shown.top, width, height);
    cards.put(id, ground.home(), saved)
}
