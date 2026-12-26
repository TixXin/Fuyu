use std::fmt;

use fuyu_api::Failure;
use serde::{Deserialize, Serialize};

/// Error codes shared by every system capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    /// This system cannot do it.
    Unsupported,
    /// The operating system has not granted a permission.
    OsPermission,
    /// The thing asked for does not exist.
    NotFound,
    /// Too many of these are already open.
    Busy,
    /// It did not finish in time.
    Timeout,
    /// The thing existed and is no longer there.
    Gone,
    /// Stored data is damaged.
    Damaged,
    /// The other end could not be reached: offline, no such host, refused.
    Unreachable,
    /// That is off limits, whoever asks.
    Protected,
    /// The request itself is wrong.
    #[serde(rename = "bad-params", alias = "invalid")]
    Invalid,
    /// Anything else.
    Failed,
}

impl Code {
    /// The code as it appears on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::OsPermission => "os-permission",
            Self::NotFound => "not-found",
            Self::Busy => "busy",
            Self::Timeout => "timeout",
            Self::Gone => "gone",
            Self::Damaged => "damaged",
            Self::Unreachable => "unreachable",
            Self::Protected => "protected",
            Self::Invalid => Failure::BAD_PARAMS,
            Self::Failed => "failed",
        }
    }
}

/// What a system capability answers when it cannot do what was asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Error {
    /// What kind of failure this is.
    pub code: Code,
    /// A sentence for logs and plugin authors, not for end users.
    pub message: String,
    /// Which operating system permission is missing, for [`Code::OsPermission`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<String>,
}

fuyu_api::setters!(Error { with_permission => permission: Option<String> });

/// The result of a system capability call.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// An error with the given code.
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            permission: None,
        }
    }

    /// A missing operating system permission, naming which one.
    pub fn os_permission(permission: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            permission: Some(permission.into()),
            ..Self::new(Code::OsPermission, message)
        }
    }

    /// [`Code::Unsupported`].
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(Code::Unsupported, message)
    }

    /// [`Code::NotFound`].
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(Code::NotFound, message)
    }

    /// [`Code::Busy`].
    pub fn busy(message: impl Into<String>) -> Self {
        Self::new(Code::Busy, message)
    }

    /// [`Code::Timeout`].
    pub fn timeout(message: impl Into<String>) -> Self {
        Self::new(Code::Timeout, message)
    }

    /// [`Code::Gone`].
    pub fn gone(message: impl Into<String>) -> Self {
        Self::new(Code::Gone, message)
    }

    /// [`Code::Damaged`].
    pub fn damaged(message: impl Into<String>) -> Self {
        Self::new(Code::Damaged, message)
    }

    /// [`Code::Unreachable`].
    pub fn unreachable(message: impl Into<String>) -> Self {
        Self::new(Code::Unreachable, message)
    }

    /// [`Code::Protected`].
    pub fn protected(message: impl Into<String>) -> Self {
        Self::new(Code::Protected, message)
    }

    /// [`Code::Invalid`].
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(Code::Invalid, message)
    }

    /// [`Code::Failed`].
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(Code::Failed, message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for Error {}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let mut failure = Failure::new(error.code.as_str(), error.message);
        failure.permission = error.permission;
        failure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_permission_survive_conversion() {
        assert_eq!(Code::Invalid.as_str(), Failure::BAD_PARAMS);
        assert_eq!(serde_json::to_string(&Code::Invalid).unwrap(), r#""bad-params""#);
        assert_eq!(serde_json::from_str::<Code>(r#""invalid""#).unwrap(), Code::Invalid);
        let failure: Failure = Error::os_permission("screen", "denied").into();
        let back: Failure = serde_json::from_slice(&serde_json::to_vec(&failure).unwrap()).unwrap();
        assert_eq!(back.permission.as_deref(), Some("screen"));
        assert_eq!(back.message, "denied");
    }
}
