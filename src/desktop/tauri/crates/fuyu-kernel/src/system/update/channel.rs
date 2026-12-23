use std::{
    future::{poll_fn, Future},
    pin::Pin,
    task::Poll,
    time::Duration,
};

use reqwest::Url;

pub const STABLE_MANIFEST: &str = "releases/latest/download/latest.json";
const BETA_MANIFEST: &str = "releases/download/beta-channel/latest.json";
const SITE_STABLE_MANIFEST: &str = "/api/update/stable/latest.json";
const SITE_BETA_MANIFEST: &str = "/api/update/beta/latest.json";

pub fn channel_endpoints(configured: &[Url], channel: &str) -> Result<Vec<Url>, String> {
    match channel {
        "stable" => Ok(configured.to_vec()),
        "beta" => {
            let mut endpoints = configured
                .iter()
                .map(|endpoint| {
                    let url = endpoint.as_str();
                    let beta = [(STABLE_MANIFEST, BETA_MANIFEST), (SITE_STABLE_MANIFEST, SITE_BETA_MANIFEST)]
                        .iter()
                        .find_map(|(stable, beta)| url.strip_suffix(stable).map(|base| format!("{base}{beta}")))
                        .ok_or_else(|| format!("Cannot derive the beta channel from {url}"))?;
                    Url::parse(&beta).map_err(|error| error.to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            endpoints.extend_from_slice(configured);
            Ok(endpoints)
        }
        other => Err(format!("Unknown update channel: {other}")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Site,
    Github,
}

pub fn source_groups(endpoints: Vec<Url>) -> Vec<(Origin, Vec<Url>)> {
    let (site, github): (Vec<Url>, Vec<Url>) = endpoints.into_iter().partition(|endpoint| {
        let path = endpoint.path();
        path.ends_with(SITE_STABLE_MANIFEST) || path.ends_with(SITE_BETA_MANIFEST)
    });
    [(Origin::Site, site), (Origin::Github, github)].into_iter().filter(|(_, group)| !group.is_empty()).collect()
}

pub fn pick_newest<T>(results: Vec<Result<Option<T>, String>>, version: impl Fn(&T) -> &str) -> Result<Option<T>, String> {
    let parsed = |found: &T| semver::Version::parse(version(found)).ok();
    let mut newest: Option<T> = None;
    let mut answered = false;
    let mut errors = Vec::new();
    for result in results {
        match result {
            Ok(found) => {
                answered = true;
                if let Some(found) = found {
                    let better = match &newest {
                        None => true,
                        Some(current) => parsed(&found) > parsed(current),
                    };
                    if better {
                        newest = Some(found);
                    }
                }
            }
            Err(error) => errors.push(error),
        }
    }
    if answered {
        Ok(newest)
    } else {
        Err(errors.join("; "))
    }
}

pub const GRACE: Duration = Duration::from_secs(3);

#[derive(Debug, PartialEq, Eq)]
pub struct Answer<T> {
    pub found: Option<T>,
    pub complete: bool,
}

pub async fn newest_answer<T, F>(checks: Vec<(Origin, F)>, version: impl Fn(&T) -> &str) -> Result<Answer<T>, String>
where
    F: Future<Output = Result<Option<T>, String>>,
{
    let mut results: Vec<Option<Result<Option<T>, String>>> = checks.iter().map(|_| None).collect();
    let mut running: Vec<(usize, Origin, Pin<Box<F>>)> =
        checks.into_iter().enumerate().map(|(slot, (origin, check))| (slot, origin, Box::pin(check))).collect();
    let mut grace: Option<Pin<Box<tokio::time::Sleep>>> = None;
    while !running.is_empty() {
        let ended = poll_fn(|cx| {
            for (at, (_, _, check)) in running.iter_mut().enumerate() {
                if let Poll::Ready(result) = check.as_mut().poll(cx) {
                    return Poll::Ready(Some((at, result)));
                }
            }
            match grace.as_mut() {
                Some(grace) => grace.as_mut().poll(cx).map(|()| None),
                None => Poll::Pending,
            }
        })
        .await;
        let Some((at, result)) = ended else { break };
        let (slot, origin, _) = running.swap_remove(at);
        if origin == Origin::Site && matches!(result, Ok(Some(_))) {
            grace = Some(Box::pin(tokio::time::sleep(GRACE)));
        }
        results[slot] = Some(result);
    }
    let complete = results.iter().all(|result| matches!(result, Some(Ok(_))));
    let found = pick_newest(results.into_iter().flatten().collect(), version)?;
    Ok(Answer { found, complete })
}

#[cfg(test)]
#[path = "channel_answer_tests.rs"]
mod answer_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(list: &[&str]) -> Vec<Url> {
        list.iter().filter_map(|url| Url::parse(url).ok()).collect()
    }

    #[test]
    fn stable_keeps_the_configured_endpoints() {
        let configured = urls(&["https://github.com/o/r/releases/latest/download/latest.json"]);
        assert_eq!(channel_endpoints(&configured, "stable"), Ok(configured));
    }

    #[test]
    fn beta_reads_the_beta_manifest_on_every_mirror_then_falls_back_to_stable() {
        let configured = urls(&[
            "https://github.com/o/r/releases/latest/download/latest.json",
            "https://gh-proxy.org/https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        let beta = urls(&[
            "https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://gh-proxy.org/https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://github.com/o/r/releases/latest/download/latest.json",
            "https://gh-proxy.org/https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        assert_eq!(channel_endpoints(&configured, "beta"), Ok(beta));
    }

    #[test]
    fn beta_derives_the_site_beta_manifest_before_the_github_ones() {
        let configured = urls(&[
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        let beta = urls(&[
            "https://fuyu.tix.xin/api/update/beta/latest.json",
            "https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        assert_eq!(channel_endpoints(&configured, "beta"), Ok(beta));
    }

    #[test]
    fn unknown_channels_and_unrecognized_endpoints_are_refused() {
        let configured = urls(&["https://example.com/update.json"]);
        assert!(channel_endpoints(&configured, "beta").is_err());
        assert!(channel_endpoints(&configured, "nightly").is_err());
    }

    #[test]
    fn the_site_and_github_are_checked_as_separate_sources() {
        let endpoints = urls(&[
            "https://fuyu.tix.xin/api/update/beta/latest.json",
            "https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://gh-proxy.org/https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        let groups = source_groups(endpoints.clone());
        assert_eq!(groups, vec![
            (Origin::Site, vec![endpoints[0].clone(), endpoints[2].clone()]),
            (Origin::Github, vec![endpoints[1].clone(), endpoints[3].clone()]),
        ]);
        assert_eq!(source_groups(urls(&["https://github.com/o/r/releases/latest/download/latest.json"])).len(), 1);
    }

    fn pick(results: Vec<Result<Option<&'static str>, String>>) -> Result<Option<&'static str>, String> {
        pick_newest(results, |version| version)
    }

    #[test]
    fn a_stale_site_does_not_hide_a_newer_github_release() {
        assert_eq!(pick(vec![Ok(Some("0.3.12-beta.1")), Ok(Some("0.3.12-beta.3"))]), Ok(Some("0.3.12-beta.3")));
        assert_eq!(pick(vec![Ok(Some("0.3.12")), Ok(Some("0.3.12-beta.3"))]), Ok(Some("0.3.12")));
        assert_eq!(pick(vec![Ok(None), Ok(Some("0.3.12-beta.3"))]), Ok(Some("0.3.12-beta.3")));
    }

    #[test]
    fn one_unreachable_source_is_not_an_error_but_both_are() {
        assert_eq!(pick(vec![Err("site down".into()), Ok(Some("0.3.12"))]), Ok(Some("0.3.12")));
        assert_eq!(pick(vec![Ok(None), Err("github down".into())]), Ok(None));
        assert_eq!(pick(vec![Err("a".into()), Err("b".into())]), Err("a; b".to_string()));
    }
}
