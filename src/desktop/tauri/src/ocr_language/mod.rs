use serde::{Deserialize, Serialize};

#[cfg(any(windows, test))]
pub(crate) mod merge;

const CJK: [&str; 3] = ["zh", "ja", "ko"];
const LATIN: [&str; 19] = ["en", "fr", "de", "es", "it", "pt", "nl", "sv", "da", "nb", "fi", "pl", "cs", "sk", "sl", "hr", "hu", "ro", "tr"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recognizer {
    pub(crate) tag: String,
    pub(crate) name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Recognizers {
    pub(crate) engine: Option<String>,
    pub(crate) installed: Vec<Recognizer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrLanguageStatus {
    installed: Vec<Recognizer>,
    latin: Option<String>,
    latin_missing: bool,
}

fn primary(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase()
}

pub(crate) fn reads_cjk(tag: &str) -> bool {
    CJK.contains(&primary(tag).as_str())
}

pub(crate) fn latin_recognizer<'a>(installed: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    installed
        .into_iter()
        .filter_map(|tag| LATIN.iter().position(|latin| *latin == primary(tag)).map(|rank| (rank, tag)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, tag)| tag)
}

pub(crate) fn status(recognizers: Recognizers) -> OcrLanguageStatus {
    let cjk = recognizers.engine.as_deref().is_some_and(reads_cjk);
    let latin = cjk.then(|| latin_recognizer(recognizers.installed.iter().map(|recognizer| recognizer.tag.as_str())).map(str::to_owned)).flatten();
    OcrLanguageStatus { latin_missing: cjk && latin.is_none(), latin, installed: recognizers.installed }
}

#[cfg(windows)]
fn read_recognizers() -> Recognizers {
    crate::win32::ocr::recognizers().unwrap_or_default()
}

#[cfg(not(windows))]
fn read_recognizers() -> Recognizers {
    Recognizers::default()
}

#[tauri::command]
pub async fn ocr_language_status() -> OcrLanguageStatus {
    tauri::async_runtime::spawn_blocking(|| status(read_recognizers())).await.unwrap_or_default()
}

#[cfg(windows)]
#[tauri::command]
pub fn ocr_open_language_settings() -> Result<(), String> {
    tauri_plugin_opener::open_url("ms-settings:regionlanguage", None::<&str>).map_err(|error| error.to_string())
}

#[cfg(not(windows))]
crate::user_error::unsupported_commands!(ocr_open_language_settings);

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::ocr_language::ocr_language_status,
            crate::ocr_language::ocr_open_language_settings,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
