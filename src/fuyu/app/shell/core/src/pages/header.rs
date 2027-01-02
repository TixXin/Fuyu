pub const GAP: f64 = 2.0;
const MENU_MAX_HEIGHT: f64 = 240.0;
const MENU_MIN_HEIGHT: f64 = 44.0;
const MENU_INSET: f64 = 8.0;
const SLACK: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderFit {
    pub icons_only: bool,
    pub visible: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeaderTabs<'a> {
    pub available: f64,
    pub beside_title: usize,
    pub with_text: &'a [f64],
    pub icons: &'a [f64],
    pub title_with_text: f64,
    pub title_with_icons: f64,
    pub row_min: f64,
    pub more: f64,
    pub gap: f64,
}

impl HeaderTabs<'_> {
    fn need(&self, widths: &[f64], title: f64, more: f64) -> f64 {
        let (beside, row) = widths.split_at(self.beside_title.min(widths.len()));
        let title: f64 = beside.iter().map(|width| width + self.gap).sum::<f64>() + title;
        let mut row_width: f64 = row.iter().sum::<f64>();
        row_width += row.len().saturating_sub(1) as f64 * self.gap;
        if more > 0.0 {
            row_width += more + if row.is_empty() { 0.0 } else { self.gap };
        }
        (title - self.gap).max(0.0) + row_width.max(self.row_min)
    }

    pub fn fit(&self) -> HeaderFit {
        let total = self.with_text.len().min(self.icons.len());
        let with_text = &self.with_text[..total];
        let icons = &self.icons[..total];
        let fit = |icons_only, visible| HeaderFit {
            icons_only,
            visible,
        };
        if total == 0 || self.available.is_nan() || self.available <= 0.0 {
            return fit(false, total);
        }
        let room = self.available + SLACK;
        if self.need(with_text, self.title_with_text, 0.0) <= room {
            return fit(false, total);
        }
        if self.need(icons, self.title_with_icons, 0.0) <= room {
            return fit(true, total);
        }
        let visible = (1..total).rev().find(|count| {
            self.need(&icons[..*count], self.title_with_icons, self.more) <= room
        });
        fit(true, visible.unwrap_or(0))
    }
}

pub fn beside_notch(available: f64, widths: &[f64], more: f64, gap: f64) -> usize {
    if available.is_nan() || available <= 0.0 {
        return widths.len();
    }
    let room = available + SLACK;
    let need =
        |count: usize| widths[..count].iter().sum::<f64>() + count.saturating_sub(1) as f64 * gap;
    if need(widths.len()) <= room {
        return widths.len();
    }
    (1..=widths.len())
        .take_while(|count| need(*count) + gap + more <= room)
        .last()
        .unwrap_or(0)
}

pub fn menu_max_height(island_bottom: f64, menu_top: f64) -> f64 {
    let room = island_bottom - menu_top - MENU_INSET;
    if room.is_nan() || room <= 0.0 {
        return MENU_MAX_HEIGHT;
    }
    room.floor().clamp(MENU_MIN_HEIGHT, MENU_MAX_HEIGHT)
}
