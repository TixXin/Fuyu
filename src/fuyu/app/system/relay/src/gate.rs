use fuyu_system_base::Caller;

pub trait Gate: Send + Sync {
    fn by_user(&self, caller: &Caller) -> bool;
    fn proxy(&self) -> Option<String>;
    fn taker(&self, agent: &str) -> Option<String>;
    fn note(&self, plugin: &str, noted: &Noted);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Noted {
    Took { agent: String, channels: Vec<String> },
    TakeRefused { agent: String, channels: Vec<String> },
    Proxied { channel: String, agent: String, allowed: bool },
    ProxyRefused { channel: String, agent: String },
    ReportRefused { agent: String, plugin: String },
}
