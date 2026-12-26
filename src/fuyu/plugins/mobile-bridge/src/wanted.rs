pub mod links {
    use serde::{Deserialize, Serialize};

    pub const TAKEN: &str = "taken";

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Listen {
        pub port: u16,
        pub path: String,
        pub health: String,
        pub most: u32,
        pub max_bytes: u32,
        pub hold_ms: u32,
        pub ping_ms: u32,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Listening {
        pub port: u16,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Dial {
        pub name: String,
        pub url: String,
        pub max_bytes: u32,
        pub ping: String,
        pub ping_ms: u32,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct HangUp {
        pub name: String,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Send {
        pub link: u64,
        pub text: String,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Hold {
        pub link: u64,
        pub for_ms: u32,
        pub reason: String,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Close {
        pub link: u64,
        pub code: u16,
        pub reason: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", tag = "kind")]
    pub enum Happened {
        Accepted { link: u64, from: String },
        Dialed { link: u64, name: String },
        Message { link: u64, text: String },
        Closed { link: u64 },
        Failed { name: String },
    }
}

pub mod lan {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Card {
        pub name: String,
        pub address: String,
        pub netmask: String,
        pub mac: String,
        pub internal: bool,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Here {
        pub host: String,
        pub cards: Vec<Card>,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Announce {
        pub service: String,
        pub name: String,
        pub port: u16,
        pub txt: Vec<String>,
    }
}
