use super::{
    INSET,
    arrange::cleared,
    cards::Cards,
    fit::usual,
    frame::{Canvas, Frame, grid},
    ground::{Ground, first, own},
};
use crate::board::size::WidgetSize;

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: String,
    pub ground: usize,
    pub frame: Frame,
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
            if home.is_none() != guests || !card.frame.is_good() {
                continue;
            }
            let ground = home.unwrap_or(first);
            let taken = on(&spots, ground, None);
            let free = cleared(card.frame, &taken, grounds[ground].canvas(), 0.0);
            spots.push(Spot {
                id: card.id.clone(),
                ground,
                frame: free.unwrap_or(card.frame),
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

pub fn fresh(size: WidgetSize, taken: &[Frame], canvas: Canvas) -> Frame {
    let (width, height) = usual(size);
    let wanted = Frame::new(grid(canvas.width - width - INSET), INSET, width, height);
    cleared(wanted, taken, canvas, super::GAP).unwrap_or(wanted)
}
