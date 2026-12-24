mod edge;
mod glide;
mod grid;
mod layout;
mod old;
mod plan;
mod target;
mod walk;

use super::{
    grid::{Grid, Room},
    layout::Layout,
    plan::Plan,
    size::WidgetSize,
};

pub const PLUGIN: &str = "maker";

pub const USUAL: Room = Room {
    width: 760.0,
    height: 250.0,
};

pub const SIX: Grid = Grid {
    columns: 6,
    rows: 2,
    scale: 1.0,
};

pub fn sized(name: &str) -> WidgetSize {
    WidgetSize::named(name).expect("a known size")
}

pub fn layout(items: &[(&str, &str)]) -> Layout {
    let mut made = Layout::default();
    for (id, size) in items {
        made.add(PLUGIN, id, sized(size))
            .expect("room for one more");
        made.items.last_mut().unwrap().id = (*id).to_owned();
    }
    made
}

pub fn opened(items: &[(&str, &str)], openers: &[&str]) -> Layout {
    let mut made = layout(items);
    for item in &mut made.items {
        item.new_page = openers.contains(&item.id.as_str());
    }
    made
}

pub fn many(sizes: &[&str]) -> Layout {
    let ids: Vec<_> = (0..sizes.len()).map(|at| format!("w{at}")).collect();
    let items: Vec<_> = ids
        .iter()
        .map(String::as_str)
        .zip(sizes.iter().copied())
        .collect();
    layout(&items)
}

pub fn order(layout: &Layout) -> Vec<&str> {
    layout.items.iter().map(|item| item.id.as_str()).collect()
}

pub fn planned(layout: &Layout, room: Room) -> Plan {
    Plan::of(layout, Grid::of(room, layout))
}

pub fn spots(layout: &Layout, grid: Grid) -> Vec<(&str, usize, usize)> {
    let cells = Plan::of(layout, grid).cells;
    let pairs = layout.items.iter().zip(cells);
    pairs
        .map(|(item, cell)| (item.id.as_str(), cell.column, cell.row))
        .collect()
}
