use fuyu_plugin::service;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pids {
    pub pids: Vec<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleTab {
    pub window: u64,
    pub pids: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Within {
    pub window: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Document,
    Tab,
    Button,
    Link,
    #[default]
    Group,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Element {
    pub id: u64,
    pub role: Role,
    pub name: String,
    pub dom_id: String,
    pub texts: Vec<String>,
    pub url: String,
    pub expanded: Option<bool>,
    pub current: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Press {
    pub window: u64,
    pub element: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wake {
    pub apps: Vec<String>,
}

service! {
    pub trait Reach as ReachV1 = "reach/v1" {
        async fn console_window(Pids) -> Option<u64>;
        async fn console_tab(ConsoleTab) -> bool;
        async fn elements(Within) -> Vec<Element>;
        async fn press(Press) -> ();
        async fn wake(Wake) -> bool;
    }
}
