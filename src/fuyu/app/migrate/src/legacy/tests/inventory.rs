use std::collections::BTreeSet;

use crate::legacy::ADOPTABLE;

const OLD_SERVICES: [&str; 10] = [
    "apple-music",
    "bark",
    "calendar",
    "mcp",
    "network-proxy",
    "plan-usage",
    "qq-mail",
    "relay-balance",
    "sync",
    "translation",
];
const OLD_PLUGINS_WITH_SECRETS: [&str; 2] = ["actions", "@fuyu/mobile-bridge"];
const BY_THE_APP: [&str; 1] = ["network-proxy"];
const NOT_YET: [&str; 2] = ["mcp", "sync"];

#[test]
fn every_old_secret_store_is_carried_or_listed_as_waiting() {
    let adopted = ADOPTABLE.iter().map(|one| one.service).filter(|service| !service.starts_with("plugin."));
    let carried: BTreeSet<&str> = adopted.chain(BY_THE_APP).collect();
    let waiting: BTreeSet<&str> = NOT_YET.into_iter().collect();
    assert!(carried.is_disjoint(&waiting), "carried and still listed as waiting: {:?}", &carried & &waiting);
    assert_eq!(&carried | &waiting, OLD_SERVICES.into_iter().collect());
}

#[test]
fn every_old_plugin_that_kept_secrets_is_carried() {
    let left: Vec<&str> = OLD_PLUGINS_WITH_SECRETS
        .into_iter()
        .filter(|id| !ADOPTABLE.iter().any(|one| one.service == format!("plugin.{id}")))
        .collect();
    assert!(left.is_empty(), "no new name takes these over: {left:?}");
}
