use serde::{Deserialize, Serialize};

pub const STATE_FILE: &str = "dev-copy.json";

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub credentials: bool,
    pub data: bool,
    pub from: Option<String>,
    pub at: u64,
}

pub fn lane_credential(target: &str, lane: u32) -> Option<String> {
    let real = format!(".{}.", crate::rename_migration::NEW_IDENTIFIER);
    let at = target.find(&real)?;
    let rest = &target[at + real.len()..];
    if rest.is_empty() || rest.starts_with("lane-") || rest.starts_with("verification.") {
        return None;
    }
    Some(format!("{}.{}.{rest}", &target[..at], super::identifier(lane)))
}

#[cfg(test)]
mod tests {
    use super::{lane_credential, State};

    #[test]
    fn the_installed_apps_credentials_get_the_lane_after_the_identifier() {
        assert_eq!(lane_credential("device-key.com.tixxin.fuyu.bark", 1).as_deref(), Some("device-key.com.tixxin.fuyu.lane-1.bark"));
        assert_eq!(lane_credential("deepl.com.tixxin.fuyu.translation", 7).as_deref(), Some("deepl.com.tixxin.fuyu.lane-7.translation"));
        assert_eq!(lane_credential("me@qq.com.com.tixxin.fuyu.qq-mail", 1).as_deref(), Some("me@qq.com.com.tixxin.fuyu.lane-1.qq-mail"));
        assert_eq!(
            lane_credential("token.com.tixxin.fuyu.plugin.dev.focusd.github-issues", 1).as_deref(),
            Some("token.com.tixxin.fuyu.lane-1.plugin.dev.focusd.github-issues")
        );
    }

    #[test]
    fn other_credentials_and_ones_that_are_a_lanes_already_are_left_alone() {
        for other in [
            "device-key.com.tixxin.fuyu.lane-1.bark",
            "device-key.com.tixxin.fuyu.lane-20.bark",
            "x.com.tixxin.fuyu.verification.abc.bark",
            "x.com.tixxin.fuyu",
            "x.com.tixxin.fuyu.",
            "x.com.tixxin.fuyuu.bark",
            "x.com.example.island.bark",
            "git:https://github.com",
        ] {
            assert_eq!(lane_credential(other, 1), None, "{other}");
        }
    }

    #[test]
    fn a_marker_from_before_the_data_copy_still_counts_its_credentials() {
        let old: State = serde_json::from_str(r#"{ "credentials": true }"#).unwrap();
        assert!(old.credentials && !old.data && old.from.is_none());
    }
}
