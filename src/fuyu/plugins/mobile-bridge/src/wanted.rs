pub mod crypto {
    use fuyu_system_base::Bytes;
    use serde::{Deserialize, Serialize};

    pub const DAMAGED: &str = "damaged";

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Load {
        pub name: String,
        pub create: bool,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Pair {
        pub key: u64,
        pub public: Bytes,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Keep {
        pub key: u64,
        pub name: String,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct With {
        pub key: u64,
        pub peer: Bytes,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", tag = "kind")]
    pub enum Use {
        #[default]
        Once,
        Send { prefix: u32 },
        Receive { prefix: u32 },
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Agree {
        pub with: Vec<With>,
        pub salt: Bytes,
        pub info: String,
        pub keys: Vec<Use>,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Bound {
        pub before: String,
        pub after: String,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Seal {
        pub key: u64,
        pub data: Bytes,
        pub bound: Bound,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Sealed {
        pub seq: u64,
        pub iv: Bytes,
        pub data: Bytes,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Open {
        pub key: u64,
        pub seq: u64,
        pub iv: Bytes,
        pub data: Bytes,
        pub bound: Bound,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Sign {
        pub key: u64,
        pub data: Bytes,
    }
}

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

pub mod approvals {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Serialize};

    pub const NOT_USER: &str = "not-user";
    pub const CHANGED: &str = "changed";
    pub const SETTLED: &str = "settled";
    pub const UNKNOWN: &str = "unknown";

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "kebab-case")]
    pub enum Kind {
        #[default]
        Tool,
        Plan,
        Question,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Choice {
        pub label: String,
        pub description: String,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Question {
        pub question: String,
        pub header: String,
        pub multi: bool,
        pub custom: bool,
        pub options: Vec<Choice>,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Approval {
        pub id: String,
        pub digest: String,
        pub agent: String,
        pub session: String,
        pub folder: String,
        pub host: String,
        pub kind: Kind,
        pub tool: String,
        pub input: String,
        pub at_ms: u64,
        pub can_decide: bool,
        pub questions: Vec<Question>,
        pub always: Vec<String>,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "kebab-case")]
    pub enum Grant {
        #[default]
        None,
        Deny,
        Allow,
        Always,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "kebab-case")]
    pub enum Verdict {
        Allow,
        Always,
        Deny,
        Answers,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Decide {
        pub id: String,
        pub digest: String,
        pub verdict: Verdict,
        #[serde(default)]
        pub message: String,
        #[serde(default)]
        pub answers: BTreeMap<String, String>,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub enum Reason {
        Decided,
        Timeout,
        #[default]
        Disconnected,
        HandedBack,
        AnsweredElsewhere,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct Closed {
        pub id: String,
        pub reason: Reason,
        pub verdict: Option<Verdict>,
    }
}
