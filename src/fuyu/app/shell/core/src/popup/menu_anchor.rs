use crate::place::Rect;

use super::{Anchor, Spot, place};

const GAP: i32 = 4;

pub fn below_menu_item(
    item: Rect,
    screen: Rect,
    work: Rect,
    notch: Option<Rect>,
    size: (u32, u32),
) -> Option<Rect> {
    if !item.is_usable() || !screen.is_usable() || !work.is_usable() || size.0 == 0 || size.1 == 0 {
        return None;
    }
    let center = item.left.checked_add(item.width / 2)?;
    let middle = item.top.checked_add(item.height / 2)?;
    if !screen.contains((center, middle)) || item.width > screen.width || item.height >= screen.height
        || item.top > work.top.max(screen.top).saturating_add(item.height)
    {
        return None;
    }
    let left = work.left.max(screen.left);
    let right = work.right().min(screen.right());
    let bottom = work.bottom().min(screen.bottom());
    let bar = item.top.checked_add(item.height)?.max(work.top);
    let safe = notch.filter(|cut| cut.is_usable()).map_or(bar, |cut| bar.max(cut.bottom()));
    let top = safe.checked_add(GAP)?;
    if right <= left || bottom <= top {
        return None;
    }
    let room = Rect::new(left, top, right - left, bottom - top);
    let width = i32::try_from(size.0).ok()?.min(room.width);
    let aim = Anchor::At((center.saturating_sub(width / 2), top));
    let spot = Spot { work: room, scale: 1.0, pointer: None, flyout: None };
    Some(place(aim, (f64::from(size.0), f64::from(size.1)), spot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_item_picks_its_own_display_in_desktop_points() {
        let primary = Rect::new(0, 0, 1512, 982);
        let other = Rect::new(-1440, -300, 1440, 900);
        let work = Rect::new(-1440, -275, 1440, 820);
        let item = Rect::new(-640, -300, 48, 24);
        let size = (320, 260);
        assert_eq!(below_menu_item(item, primary, primary, None, size), None);
        assert_eq!(below_menu_item(item, other, work, None, size), Some(Rect::new(-776, -271, 320, 260)));
    }

    #[test]
    fn auto_hide_leaves_room_for_the_revealed_item_and_the_notch() {
        let screen = Rect::new(0, 0, 1512, 982);
        let notch = Rect::new(660, 0, 192, 38);
        let item = Rect::new(860, 0, 60, 24);
        let frame = |cut| below_menu_item(item, screen, screen, cut, (380, 559)).unwrap();
        assert_eq!(frame(None), Rect::new(700, 28, 380, 559));
        assert_eq!(frame(Some(notch)), Rect::new(700, 42, 380, 559));
    }

    #[test]
    fn both_sides_and_oversized_windows_stay_in_the_available_work_area() {
        let screen = Rect::new(0, 0, 800, 600);
        let work = Rect::new(60, 24, 740, 540);
        let frame = |x, size| below_menu_item(Rect::new(x, 0, 40, 24), screen, work, None, size);
        assert_eq!(frame(0, (300, 240)), Some(Rect::new(60, 28, 300, 240)));
        assert_eq!(frame(760, (300, 240)), Some(Rect::new(500, 28, 300, 240)));
        assert_eq!(frame(760, (900, 900)), Some(Rect::new(60, 28, 740, 536)));
    }

    #[test]
    fn unusable_or_detached_items_have_no_override() {
        let screen = Rect::new(0, 0, 1200, 800);
        for item in [Rect::default(), Rect::new(-40, 0, 32, 24), Rect::new(100, 400, 30, 24)] {
            assert_eq!(below_menu_item(item, screen, screen, None, (380, 559)), None);
        }
    }
}
