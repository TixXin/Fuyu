use std::cmp::Ordering;

use gpui::SharedString;

use crate::{control::Draw, text::Span, theme::Tone};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Fixed(f32),
    Share(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub id: SharedString,
    pub title: SharedString,
    pub side: Side,
    pub width: Width,
    pub least: f32,
    pub sorts: bool,
}

impl Column {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), title: title.into(), side: Side::Start, width: Width::Share(1.0), least: 72.0, sorts: false }
    }

    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn width(mut self, width: Width) -> Self {
        self.width = width;
        self
    }

    pub fn least(mut self, least: f32) -> Self {
        self.least = least;
        self
    }

    pub fn sorts(mut self) -> Self {
        self.sorts = true;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Key {
    #[default]
    None,
    Number(f64),
    Words(SharedString),
}

#[derive(Clone, Default)]
pub struct Cell {
    pub words: SharedString,
    pub spans: Vec<Span>,
    pub draw: Option<Draw>,
    pub key: Key,
}

impl Cell {
    pub fn words(words: impl Into<SharedString>) -> Self {
        let words = words.into();
        Self { spans: vec![Span::new(words.clone())], key: Key::Words(words.clone()), words, draw: None }
    }

    pub fn number(words: impl Into<SharedString>, number: f64) -> Self {
        Self { key: Key::Number(number), ..Self::words(words) }
    }

    pub fn draw(words: impl Into<SharedString>, draw: Draw) -> Self {
        Self { draw: Some(draw), ..Self::words(words) }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.spans = self.spans.into_iter().map(|span| span.tone(tone)).collect();
        self
    }

    pub fn by(mut self, key: Key) -> Self {
        self.key = key;
        self
    }
}

#[derive(Clone, Default)]
pub struct Line {
    pub id: SharedString,
    pub cells: Vec<Cell>,
    pub presses: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sort {
    pub column: SharedString,
    pub down: bool,
}

fn rank(one: &Key, other: &Key, down: bool) -> Ordering {
    let way = |order: Ordering| if down { order.reverse() } else { order };
    match (one, other) {
        (Key::Number(one), Key::Number(other)) => way(one.total_cmp(other)),
        (Key::Words(one), Key::Words(other)) => way(one.to_lowercase().cmp(&other.to_lowercase())),
        (Key::None, Key::None) => Ordering::Equal,
        (Key::None, _) => Ordering::Greater,
        (_, Key::None) => Ordering::Less,
        (Key::Number(_), Key::Words(_)) => Ordering::Less,
        (Key::Words(_), Key::Number(_)) => Ordering::Greater,
    }
}

pub(super) fn order(columns: &[Column], lines: &[Line], sort: Option<&Sort>) -> Vec<usize> {
    let mut order: Vec<_> = (0..lines.len()).collect();
    let Some((at, down)) = sort.and_then(|sort| Some((columns.iter().position(|column| column.id == sort.column)?, sort.down))) else {
        return order;
    };
    let none = Key::None;
    let key = |line: usize| lines[line].cells.get(at).map_or(&none, |cell| &cell.key);
    order.sort_by(|one, other| rank(key(*one), key(*other), down));
    order
}

pub(super) fn starts_down(columns: &[Column], lines: &[Line], column: &str) -> bool {
    columns.iter().position(|one| one.id == column).is_some_and(|at| lines.iter().any(|line| matches!(line.cells.get(at).map(|cell| &cell.key), Some(Key::Number(_)))))
}

pub(super) fn widths(columns: &[Column], set: impl Fn(&Column) -> Option<f32>, room: f32) -> Vec<f32> {
    let share = |column: &Column| if set(column).is_some() { 0.0 } else if let Width::Share(share) = column.width { share.max(0.0) } else { 0.0 };
    let fixed = |column: &Column| set(column).or(if let Width::Fixed(wide) = column.width { Some(wide) } else { None });
    let mut made: Vec<_> = columns.iter().map(fixed).collect();
    loop {
        let left = room - made.iter().flatten().sum::<f32>();
        let shares: f32 = columns.iter().zip(&made).filter(|(_, made)| made.is_none()).map(|(column, _)| share(column)).sum();
        let small = columns.iter().zip(&made).position(|(column, made)| made.is_none() && (shares <= 0.0 || left * share(column) / shares < column.least));
        match small {
            Some(at) => made[at] = Some(columns[at].least),
            None => return columns.iter().zip(&made).map(|(column, made)| made.unwrap_or_else(|| left * share(column) / shares)).collect(),
        }
    }
}
