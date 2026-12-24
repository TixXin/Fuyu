use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    OtherSecret,
    Clipboard,
    Program,
    OutsideFile,
    Domain,
    Lent,
    Notifications,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    Read,
    Write,
    Delete,
}

impl Touch {
    fn verb(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Delete => "delete",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    pub plugin: String,
    pub what: What,
    pub detail: String,
}

pub type Tracer = Arc<dyn Fn(Trace) + Send + Sync>;

pub fn silent() -> Tracer {
    Arc::new(|_| {})
}

pub fn record(tracer: &Tracer, plugin: &str, what: What, detail: impl Into<String>) {
    tracer(Trace {
        plugin: plugin.to_owned(),
        what,
        detail: detail.into(),
    });
}

pub fn record_file(tracer: &Tracer, plugin: &str, touch: Touch, path: &str) {
    let detail = format!("{} {path}", touch.verb());
    record(tracer, plugin, What::OutsideFile, detail);
}
