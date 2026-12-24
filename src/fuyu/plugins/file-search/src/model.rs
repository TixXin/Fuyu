use fuyu_plugin::view::Span;
use serde::{Deserialize, Serialize};

pub const MAX_QUERY: usize = 200;
pub const MAX_PATH: usize = 1_024;
pub const RECENT: usize = 8;
pub const ID_MOST: usize = 200;

const MAX_ENDING: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub path: String,
    #[serde(default)]
    pub dir: bool,
}

impl Hit {
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into(), dir: false }
    }

    fn cut(&self) -> (&str, &str) {
        let path = self.path.trim_end_matches('/');
        match path.rsplit_once('/') {
            Some(("", name)) => ("/", name),
            Some((folder, name)) => (folder, name),
            None => ("", path),
        }
    }

    pub fn name(&self) -> &str {
        self.cut().1
    }

    pub fn folder(&self) -> &str {
        self.cut().0
    }
}

pub fn normalize_query(text: &str) -> String {
    let flat: String = text.chars().map(|one| if matches!(one, '\r' | '\n' | '\t' | '\0') { ' ' } else { one }).collect();
    flat.trim().chars().take(MAX_QUERY).collect()
}

pub fn normalize_path(text: &str) -> String {
    let flat: String = text.chars().filter(|one| !matches!(one, '\r' | '\n' | '\t' | '\0')).collect();
    let trimmed = flat.trim();
    let bare = trimmed.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).map_or(trimmed, str::trim);
    let path: String = bare.chars().take(MAX_PATH).collect();
    path.replace('\\', "/").trim_end_matches('/').to_owned()
}

pub fn is_full(path: &str) -> bool {
    path.starts_with('/') || matches!(path.as_bytes(), [drive, b':', b'/', ..] if drive.is_ascii_alphabetic())
}

pub fn key(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

pub fn on_network(path: &str) -> bool {
    let path = key(path);
    path.strip_prefix("//").is_some_and(|rest| rest.strip_prefix("?/").or_else(|| rest.strip_prefix("./")).is_none_or(|device| device.starts_with("unc/")))
}

pub fn native(path: &str, windows: bool) -> String {
    if windows { path.replace('/', "\\") } else { path.to_owned() }
}

pub fn es_terms(query: &str) -> Vec<String> {
    let terms = query.split_whitespace().map(|term| term.replace('"', ""));
    let terms = terms.map(|term| term.trim_start_matches(['-', '/']).to_owned());
    terms.filter(|term| !term.is_empty()).collect()
}

pub fn es_args(terms: Vec<String>, limit: usize) -> Vec<String> {
    let fixed = ["-n".to_owned(), (limit + 1).to_string(), "-cp".to_owned(), "65001".to_owned()];
    fixed.into_iter().chain(terms).collect()
}

pub fn mdfind_args(query: &str, only_in: &[String]) -> Vec<String> {
    let scope = only_in.iter().flat_map(|folder| ["-onlyin".to_owned(), folder.clone()]);
    scope.chain(["-name".to_owned(), query.to_owned()]).collect()
}

pub fn hits_of(printed: &str, cut: bool, windows: bool, limit: usize) -> (Vec<Hit>, bool) {
    let mut lines: Vec<&str> = printed.trim_start_matches('\u{feff}').lines().collect();
    if cut && !printed.ends_with('\n') {
        lines.pop();
    }
    let lines: Vec<&str> = lines.into_iter().map(str::trim).filter(|line| !line.is_empty()).collect();
    let more = cut || lines.len() > limit;
    let mut hits: Vec<Hit> = Vec::new();
    for line in lines {
        let path = if windows { line.replace('\\', "/") } else { line.to_owned() };
        let hit = Hit::new(path);
        if hit.name().is_empty() || hits.iter().any(|known| known.path == hit.path) {
            continue;
        }
        hits.push(hit);
        if hits.len() >= limit {
            break;
        }
    }
    (hits, more)
}

pub fn ignored(name: &str) -> bool {
    let lower = name.to_lowercase();
    name.starts_with('.')
        || name.starts_with("~$")
        || matches!(lower.as_str(), "desktop.ini" | ".localized")
        || lower.starts_with("thumbs.") && lower.ends_with("db")
}

pub fn ending(name: &str) -> Option<String> {
    let (stem, ending) = name.rsplit_once('.')?;
    let fits = !stem.is_empty() && !ending.is_empty() && ending.len() <= MAX_ENDING && ending.chars().all(char::is_alphanumeric);
    fits.then(|| ending.to_lowercase())
}

pub fn score(query: &str, name: &str) -> f32 {
    let query = query.trim().to_lowercase();
    let lower = name.to_lowercase();
    let stem = lower.rsplit_once('.').map_or(lower.as_str(), |(stem, _)| if stem.is_empty() { lower.as_str() } else { stem });
    if lower == query || stem == query {
        0.85
    } else if lower.starts_with(&query) {
        0.7
    } else {
        0.5
    }
}

fn lower(one: char) -> char {
    one.to_lowercase().next().unwrap_or(one)
}

pub fn spans(name: &str, query: &str) -> Vec<Span> {
    let wanted: Vec<char> = query.trim().chars().map(lower).collect();
    let letters: Vec<(usize, char)> = name.char_indices().collect();
    let at = (!wanted.is_empty() && wanted.len() <= letters.len())
        .then(|| (0..=letters.len() - wanted.len()).find(|from| wanted.iter().zip(&letters[*from..]).all(|(want, (_, have))| *want == lower(*have))))
        .flatten();
    let Some(from) = at else { return vec![Span::new(name)] };
    let start = letters[from].0;
    let end = letters.get(from + wanted.len()).map_or(name.len(), |(byte, _)| *byte);
    let parts = [Span::new(&name[..start]), Span::new(&name[start..end]).mark(), Span::new(&name[end..])];
    parts.into_iter().filter(|span| !span.text.is_empty()).collect()
}

pub fn shorten(folder: &str, home: &str) -> String {
    let under = folder.strip_prefix(home).filter(|rest| !home.is_empty() && (rest.is_empty() || rest.starts_with('/')));
    under.map_or_else(|| folder.to_owned(), |rest| format!("~{rest}"))
}

pub fn item_id(path: &str) -> String {
    if path.chars().count() <= ID_MOST {
        return path.to_owned();
    }
    let hash = path.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("long:{hash:016x}")
}
