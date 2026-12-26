use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub(crate) struct Version;

impl TryFrom<u32> for Version {
    type Error = &'static str;

    fn try_from(version: u32) -> Result<Self, Self::Error> {
        match version {
            0 | 1 => Ok(Self),
            _ => Err("unsupported agent state version"),
        }
    }
}

impl From<Version> for u32 {
    fn from(_: Version) -> Self { 1 }
}
