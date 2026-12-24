use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    OtherSecret,
    Program,
    OutsideFile,
    Domain,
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
