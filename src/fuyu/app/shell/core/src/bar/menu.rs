use super::items::{Offered, Placement, arrange, set_hidden};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub offered: Offered,
    pub owner: String,
    pub owner_name: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuRow {
    pub id: String,
    pub name: String,
    pub shown: bool,
}

fn offered(items: &[MenuItem]) -> Vec<Offered> {
    items.iter().map(|item| item.offered.clone()).collect()
}

pub fn item_name(item: &MenuItem, items: &[MenuItem]) -> String {
    if let Some(label) = item.label.as_deref().filter(|label| !label.is_empty()) {
        return label.to_owned();
    }
    let owner = if item.owner_name.is_empty() {
        &item.owner
    } else {
        &item.owner_name
    };
    let siblings = items.iter().filter(|other| other.owner == item.owner);
    if siblings.count() > 1 {
        format!("{} · {}", owner, item.offered.id)
    } else {
        owner.clone()
    }
}

pub fn menu_rows(items: &[MenuItem], saved: &[Placement]) -> Vec<MenuRow> {
    arrange(&offered(items), saved)
        .into_iter()
        .filter_map(|placement| {
            let item = items.iter().find(|item| item.offered.id == placement.id)?;
            Some(MenuRow {
                name: item_name(item, items),
                shown: !placement.hidden,
                id: placement.id,
            })
        })
        .collect()
}

pub fn toggle(items: &[MenuItem], saved: &[Placement], id: &str) -> Vec<Placement> {
    let mut placements = arrange(&offered(items), saved);
    let hidden = placements
        .iter()
        .find(|placement| placement.id == id)
        .is_some_and(|placement| placement.hidden);
    set_hidden(&mut placements, id, !hidden);
    placements
}
