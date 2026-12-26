use std::{fs, io::Read, path::Path};

use serde_json::Value;

use super::{
    claude_desktop,
    merged_usage::AgentUsage,
    usage::{UsageSource, UsageWindow, USAGE_FRESH_MS},
};

const FILE: &str = "plan-usage-history.json";
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const FIVE_HOURS_MS: i64 = 5 * 3_600_000;
const SEVEN_DAYS_MS: i64 = 7 * 24 * 3_600_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub at: i64,
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
}

pub fn read(home_dir: &Path, organization: Option<&str>, now_ms: i64) -> Option<Sample> {
    claude_desktop::app_dirs(home_dir)
        .into_iter()
        .filter_map(|dir| {
            let mut text = String::new();
            fs::File::open(dir.join(FILE)).ok()?.take(MAX_BYTES).read_to_string(&mut text).ok()?;
            latest(&text, organization, now_ms)
        })
        .max_by_key(|sample| sample.at)
}

pub fn latest(text: &str, organization: Option<&str>, now_ms: i64) -> Option<Sample> {
    let history: Value = serde_json::from_str(text).ok()?;
    let percent = |value: &Value| value.as_f64().filter(|used| used.is_finite()).map(|used| used.clamp(0.0, 100.0));
    history["samples"]
        .as_array()?
        .iter()
        .filter(|sample| organization.is_none_or(|wanted| sample["org"].as_str() == Some(wanted)))
        .filter_map(|sample| {
            let sample = Sample {
                at: sample["t"].as_i64().filter(|at| *at > 0 && *at <= now_ms)?,
                five_hour: percent(&sample["u"]["fh"]),
                seven_day: percent(&sample["u"]["sd"]),
            };
            (sample.five_hour.is_some() || sample.seven_day.is_some()).then_some(sample)
        })
        .max_by_key(|sample| sample.at)
}

pub fn fill_in(usage: Option<AgentUsage>, sample: Option<Sample>, now_ms: i64) -> Option<AgentUsage> {
    let Some(sample) = sample else { return usage };
    if usage.as_ref().and_then(|usage| usage.updated_at).is_some_and(|at| at >= sample.at) {
        return usage;
    }
    let age = now_ms - sample.at;
    let window = |used: Option<f64>, length: i64, before: Option<&UsageWindow>| {
        used.filter(|_| age < length).map(|used| UsageWindow {
            name: String::new(),
            used,
            resets_at: before.and_then(|before| before.resets_at).filter(|reset| *reset > sample.at),
        })
    };
    let before = usage.as_ref();
    let five_hour = window(sample.five_hour, FIVE_HOURS_MS, before.and_then(|usage| usage.five_hour.as_ref()));
    let seven_day = window(sample.seven_day, SEVEN_DAYS_MS, before.and_then(|usage| usage.seven_day.as_ref()));
    if five_hour.is_none() && seven_day.is_none() {
        return usage;
    }
    let (plan, error, reset_credits) = usage
        .map(|usage| (usage.plan, usage.error, usage.reset_credits))
        .unwrap_or_default();
    Some(AgentUsage {
        updated_at: Some(sample.at),
        five_hour,
        seven_day,
        models: Vec::new(),
        plan,
        source: UsageSource::ClaudeDesktop,
        error: error.filter(|_| age >= USAGE_FRESH_MS),
        reset_credits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude_usage::{UsageError, UsageErrorKind};

    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const NOW: i64 = 1_798_085_000_000;

    fn stale(at: i64, seven_day_reset: i64) -> AgentUsage {
        AgentUsage {
            updated_at: Some(at),
            five_hour: Some(UsageWindow { name: String::new(), used: 12.0, resets_at: Some(at + HOUR) }),
            seven_day: Some(UsageWindow { name: String::new(), used: 48.0, resets_at: Some(seven_day_reset) }),
            models: Vec::new(),
            plan: Some("Max".into()),
            source: UsageSource::Api,
            error: Some(UsageError { kind: UsageErrorKind::NoCredentials, message: "m".into() }),
            reset_credits: Vec::new(),
        }
    }

    fn sample(at: i64) -> Option<Sample> {
        Some(Sample { at, five_hour: Some(2.0), seven_day: Some(100.0) })
    }

    #[test]
    fn takes_the_newest_sample_of_the_signed_in_organization() {
        let text = format!(
            r#"{{"version":2,"samples":[
                {{"t":{},"org":"a","u":{{"fh":2,"sd":100}}}},
                {{"t":{},"org":"a","u":{{"fh":1,"sd":66}}}},
                {{"t":{},"org":"b","u":{{"fh":9,"sd":9}}}},
                {{"t":{},"org":"a","u":{{"fh":7,"sd":7}}}},
                {{"t":{},"org":"a","u":{{}}}}]}}"#,
            NOW - 5 * MINUTE,
            NOW - HOUR,
            NOW - MINUTE,
            NOW + HOUR,
            NOW,
        );
        assert_eq!(latest(&text, Some("a"), NOW), sample(NOW - 5 * MINUTE));
        assert_eq!(latest(&text, None, NOW).map(|sample| sample.at), Some(NOW - MINUTE));
        assert_eq!(latest(&text, Some("c"), NOW), None);
        assert_eq!(latest("not json", None, NOW), None);
    }

    #[test]
    fn a_fresh_sample_replaces_two_day_old_numbers_and_the_sign_in_error() {
        let old = stale(NOW - 48 * HOUR, NOW + HOUR);
        let filled = fill_in(Some(old), sample(NOW - 5 * MINUTE), NOW).unwrap();
        assert_eq!((filled.source, filled.updated_at), (UsageSource::ClaudeDesktop, Some(NOW - 5 * MINUTE)));
        let five_hour = filled.five_hour.unwrap();
        let seven_day = filled.seven_day.unwrap();
        assert_eq!((five_hour.used, five_hour.resets_at), (2.0, None));
        assert_eq!((seven_day.used, seven_day.resets_at), (100.0, Some(NOW + HOUR)));
        assert_eq!(filled.plan.as_deref(), Some("Max"));
        assert_eq!(filled.error, None);
        assert_eq!(fill_in(None, sample(NOW), NOW).and_then(|usage| usage.seven_day).map(|week| week.used), Some(100.0));
    }

    #[test]
    fn an_old_sample_keeps_the_error_and_drops_windows_that_must_have_reset() {
        let old = stale(NOW - 48 * HOUR, NOW + HOUR);
        let filled = fill_in(Some(old.clone()), sample(NOW - 6 * HOUR), NOW).unwrap();
        assert_eq!(filled.five_hour, None);
        assert_eq!(filled.seven_day.map(|week| week.used), Some(100.0));
        assert_eq!(filled.error.map(|error| error.kind), Some(UsageErrorKind::NoCredentials));

        assert_eq!(fill_in(Some(old.clone()), sample(NOW - 72 * HOUR), NOW), Some(old.clone()));
        assert_eq!(fill_in(Some(old.clone()), None, NOW), Some(old));
        assert_eq!(fill_in(None, sample(NOW - 8 * 24 * HOUR), NOW), None);
    }
}
