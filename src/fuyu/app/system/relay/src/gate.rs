use fuyu_system_base::Caller;

pub trait Gate: Send + Sync {
    fn by_user(&self, caller: &Caller) -> bool;
    fn proxy(&self) -> Option<String>;
    fn taker(&self, agent: &str) -> Option<String>;
    fn head(&self, plugin: &str) -> Option<String>;
    fn note(&self, plugin: &str, noted: &Noted);
    fn write_down(&self, plugin: &str, noted: &Noted) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Noted {
    Took { agent: String, channels: Vec<String> },
    TakeRefused { agent: String, channels: Vec<String> },
    Proxied { channel: String, agent: String, allowed: bool },
    ProxyRefused { channel: String, agent: String },
    PhoneAllowed { channel: String, agent: String, phone: String },
    PhoneMissed { channel: String, agent: String, phone: String },
    PhoneRefused { channel: String, agent: String, phone: Option<String> },
    ReportRefused { agent: String, plugin: String },
}
