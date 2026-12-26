use std::collections::{HashMap, HashSet};

use app_kit::Lang;
use gpui::SharedString;

use super::setting::source_id;
use crate::Offer;

pub(super) fn available(mut offers: Vec<Offer>) -> Vec<Offer> {
    let mut seen = HashSet::new();
    offers.retain(|offer| source_id(&offer.key).is_some() && seen.insert(offer.key.clone()));
    offers
}

fn identifiers(plugin: &str, id: &str) -> Vec<String> {
    let mut options = vec![plugin.to_owned(), format!("#{id}"), format!("{plugin}#{id}")];
    if let Some((owner, name)) = plugin.split_once('/') {
        for part in [owner, name].into_iter().filter(|part| !part.is_empty()) {
            options.push(part.to_owned());
            options.push(format!("{part}#{id}"));
        }
    }
    options.sort_by_key(|option| option.chars().count());
    options.dedup();
    options
}

pub(super) fn labels(offers: &[Offer], lang: Lang) -> Vec<SharedString> {
    let mut names = Vec::with_capacity(offers.len());
    let mut groups = HashMap::<SharedString, Vec<usize>>::new();
    for offer in offers {
        let name = offer.name(lang);
        let name = if name.trim().is_empty() { offer.key.clone().into() } else { name };
        groups.entry(name.clone()).or_default().push(names.len());
        names.push(name);
    }
    for (name, group) in groups.into_iter().filter(|(_, group)| group.len() > 1) {
        let mut counts = HashMap::<String, usize>::new();
        let mut candidates = Vec::new();
        for at in group {
            let key = &offers[at].key;
            let Some((plugin, id)) = source_id(key) else { continue };
            let options = identifiers(plugin, id);
            for option in &options {
                *counts.entry(option.clone()).or_default() += 1;
            }
            candidates.push((at, options));
        }
        for (at, options) in candidates {
            let suffix = options.iter().find(|option| counts[*option] == 1).unwrap_or(&offers[at].key);
            names[at] = format!("{name} · {suffix}").into();
        }
    }
    names
}
