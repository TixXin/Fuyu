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
