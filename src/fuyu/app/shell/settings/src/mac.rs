use app_kit::{
    Lang,
    form::{Section, Value},
};
use serde::{Deserialize, Serialize};

pub const PREFIX: &str = "mac/";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacSettings {}

pub fn sections(_page: &str, _now: &MacSettings, _is_mac: bool, _lang: Lang) -> Vec<Section> {
    Vec::new()
}

pub fn store(_settings: &mut MacSettings, _key: &str, _value: &Value) -> bool {
    false
}
