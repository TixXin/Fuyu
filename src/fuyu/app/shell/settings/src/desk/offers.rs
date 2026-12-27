use app_kernel::{Plugin, Status};
use fuyu_api::{Point, Words};

use super::available;
use crate::Offer;

fn is_on_screen(plugin: &Plugin) -> bool {
    available(plugin) && !matches!(plugin.status, Status::NotNeeded)
}

pub(super) fn home() -> Offer {
    let title = Words::new("首页".into(), "Home".into());
    Offer { key: "fuyu#home".into(), from: title.clone(), title }
}

pub(super) fn offers(plugins: &[Plugin], point: Point) -> Vec<Offer> {
    let on = plugins.iter().filter(|plugin| match point {
        Point::Widget => available(plugin),
        _ => is_on_screen(plugin),
    });
    on.filter_map(|plugin| Some((&plugin.id, plugin.manifest.as_ref()?)))
        .flat_map(|(id, manifest)| {
            let of_kind = manifest.points.iter().filter(move |one| one.kind == point);
            of_kind.map(move |one| Offer {
                key: format!("{id}#{}", one.id),
                title: one.title.clone(),
                from: manifest.title.clone(),
            })
        })
        .collect()
}

pub(super) fn pages(plugins: &[Plugin]) -> Vec<Offer> {
    let mut made = offers(plugins, Point::IslandPage);
    made.sort_by(|a, b| a.key.cmp(&b.key));
    made.insert(0, home());
    made
}

pub(super) fn tray_offers(plugins: &[Plugin]) -> Vec<Offer> {
    let on = plugins.iter().filter(|plugin| is_on_screen(plugin));
    on.filter_map(|plugin| {
        let manifest = plugin.manifest.as_ref()?;
        let point = manifest.points.iter().find(|one| one.kind == Point::Tray)?;
        Some(Offer {
            key: plugin.id.to_string(),
            title: point.title.clone(),
            from: manifest.title.clone(),
        })
    })
    .collect()
}
