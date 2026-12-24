use super::{
    grid::Grid,
    layout::{Item, Layout},
    plan::Plan,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Board { x: f64, y: f64 },
    Page(usize),
    New,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub layout: Layout,
    pub page: usize,
    pub fresh: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lifted {
    pub rest: Layout,
    pub item: Item,
}

pub fn lift(layout: &Layout, id: &str) -> Option<Lifted> {
    let at = layout.index(id)?;
    let mut rest = layout.clone();
    let mut item = rest.items.remove(at);
    if item.new_page
        && let Some(follower) = rest.items.get_mut(at)
    {
        follower.new_page = true;
    }
    item.new_page = false;
    Some(Lifted { rest, item })
}

impl Lifted {
    fn put(&self, at: usize, new_page: bool, grid: Grid, fresh: bool) -> Target {
        let mut layout = self.rest.clone();
        let mut item = self.item.clone();
        item.new_page = new_page;
        layout.items.insert(at, item);
        let page = Plan::of(&layout, grid).page_of(at);
        Target {
            layout,
            page,
            fresh,
        }
    }

    fn on_new_page(&self, grid: Grid) -> Target {
        let end = self.rest.items.len();
        self.put(end, end > 0, grid, true)
    }

    fn on_board(&self, x: f64, y: f64, grid: Grid) -> Target {
        let plan = Plan::of(&self.rest, grid);
        let page = (x / grid.page_step()).floor().max(0.0) as usize;
        if page >= plan.pages() {
            return self.on_new_page(grid);
        }
        let target = self.put(plan.insert_at(x, y), false, grid, false);
        if target.page == page {
            return target;
        }
        self.on_page(page, grid)
    }

    fn on_page(&self, page: usize, grid: Grid) -> Target {
        let plan = Plan::of(&self.rest, grid);
        let Some(last) = plan.on_page(page).last() else {
            return self.on_new_page(grid);
        };
        (0..=last + 1)
            .rev()
            .map(|at| self.put(at, false, grid, false))
            .find(|target| target.page == page)
            .unwrap_or_else(|| self.put(last + 1, false, grid, false))
    }

    pub fn aim(&self, spot: Spot, grid: Grid) -> Target {
        match spot {
            Spot::Board { x, y } => self.on_board(x, y, grid),
            Spot::Page(page) => self.on_page(page, grid),
            Spot::New => self.on_new_page(grid),
        }
    }

    pub fn pages(&self, grid: Grid) -> usize {
        Plan::of(&self.rest, grid).pages()
    }

    pub fn pushed(&self, target: &Target, grid: Grid) -> Vec<String> {
        let before = Plan::of(&self.rest, grid);
        let after = Plan::of(&target.layout, grid);
        let items = target.layout.items.iter().enumerate();
        items
            .filter(|(at, item)| {
                let was = self.rest.index(&item.id);
                was.is_some_and(|was| after.page_of(*at) > before.page_of(was))
            })
            .map(|(_, item)| item.id.clone())
            .collect()
    }
}

impl Target {
    pub fn settled(mut self) -> Layout {
        self.layout.clear_stray_page();
        self.layout
    }
}

pub fn nudged(layout: &Layout, id: &str, forward: bool, grid: Grid) -> Option<Layout> {
    let lifted = lift(layout, id)?;
    let at = layout.index(id)?;
    let was = Plan::of(layout, grid).cells[at];
    let places: Vec<_> = if forward {
        (at + 1..=lifted.rest.items.len()).collect()
    } else {
        let end = at + usize::from(layout.items[at].new_page);
        (0..end).rev().collect()
    };
    places.into_iter().find_map(|to| {
        let moved = lifted.put(to, false, grid, false).settled();
        (Plan::of(&moved, grid).cells[to] != was).then_some(moved)
    })
}

pub fn to_page(layout: &Layout, id: &str, forward: bool, grid: Grid) -> Option<Layout> {
    let lifted = lift(layout, id)?;
    let plan = Plan::of(layout, grid);
    let page = plan.page_of(layout.index(id)?);
    let is_alone = plan.on_page(page).count() == 1;
    let to = match (forward, is_alone) {
        (true, false) => page + 1,
        (true, true) => Some(page).filter(|page| *page < lifted.pages(grid))?,
        (false, _) => page.checked_sub(1)?,
    };
    let target = lifted.aim(Spot::Page(to), grid);
    (is_alone || target.page != page).then(|| target.settled())
}
