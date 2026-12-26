use fuyu_api::PluginRuntime;
use semver::Version;

use super::{
    index::{Listing, Release},
    revoked::Revoked,
};

const DAY: i64 = 24 * 60 * 60 * 1000;
const COOLING_DAYS: i64 = 3;

pub struct Host<'a> {
    pub version: &'a Version,
    pub system: &'a str,
    pub offers: &'a dyn Fn(&str) -> bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice<'l> {
    pub install: Option<&'l Release>,
    pub update: Option<&'l Release>,
    pub by_itself: Option<&'l Release>,
}

impl Release {
    fn fits(&self, host: &Host) -> bool {
        let here = self.systems.is_empty() || self.systems.iter().any(|system| system == host.system);
        let old_enough = self.min_fuyu.as_ref().is_none_or(|least| host.version >= least);
        here && old_enough && self.needs.iter().all(|need| (host.offers)(need))
    }

    fn has_cooled(&self, official: bool, now: i64) -> bool {
        let on_trial = official && !self.version.pre.is_empty();
        let hurries = self.urgent && !self.changes_data;
        let age = now.saturating_sub(self.published_at.as_millisecond());
        on_trial || hurries || age >= COOLING_DAYS * DAY
    }
}

pub fn choose<'l>(
    listing: &'l Listing,
    host: &Host,
    revoked: &Revoked,
    installed: Option<(Version, PluginRuntime)>,
    beta: bool,
    now: i64,
) -> Choice<'l> {
    if !listing.official && revoked.others_need_more_than(host.version) {
        return Choice::default();
    }
    let id = &listing.id;
    let all: Vec<&Release> = listing
        .releases
        .iter()
        .filter(|release| release.fits(host) && (beta || release.version.pre.is_empty()))
        .filter(|release| revoked.stops(id, release.version_text()).is_none())
        .collect();
    let quiet = |release: &&&Release| revoked.of(id, release.version_text()).is_none();
    let cooled = |release: &&&Release| release.has_cooled(listing.official, now);
    let Some((installed, runtime)) = installed else {
        let first = all.iter().filter(quiet).find(|release| listing.official || cooled(release));
        return Choice {
            install: first.or_else(|| all.iter().find(quiet)).copied(),
            ..Choice::default()
        };
    };
    let same_runtime = |release: &&&Release| release.runtime == runtime;
    let newer = |release: &&&Release| release.version.cmp_precedence(&installed).is_gt();
    Choice {
        install: None,
        update: all.iter().filter(quiet).find(newer).copied(),
        by_itself: all.iter().filter(quiet).filter(same_runtime).filter(cooled).find(newer).copied(),
    }
}
