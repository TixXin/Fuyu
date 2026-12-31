#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Overview,
    Page(&'static str),
    Plugin(String),
    Field {
        page: &'static str,
        plugin: Option<String>,
        key: String,
    },
}

impl Target {
    pub fn page_order() -> Self {
        Self::Field { page: "panel", plugin: None, key: "island/layout.pages".into() }
    }
}
