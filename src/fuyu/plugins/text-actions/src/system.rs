use serde::{Deserialize, Serialize};

pub const ACCESSIBILITY: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub target: String,
}

fuyu_plugin::service! {
    pub trait Shell as ShellV1 = "shell-integration/v1" {
        async fn open(Open) -> ();
    }
}
