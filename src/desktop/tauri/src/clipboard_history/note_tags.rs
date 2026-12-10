const MAX_EXCLUDED_APPS: usize = 50;
const MAX_TAGS: usize = 8;
const MAX_TAG_CHARACTERS: usize = 16;

pub(super) fn normalized_app_names(names: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    for name in names {
        let name = name.trim().to_lowercase();
        if !name.is_empty() && !seen.contains(&name) && seen.len() < MAX_EXCLUDED_APPS {
            seen.push(name);
        }
    }
    seen
}

pub(crate) fn split_note_tags(note: &str) -> (String, Vec<String>) {
    let (tags, words): (Vec<&str>, Vec<&str>) = note
        .split_whitespace()
        .partition(|word| word.len() > 1 && (word.starts_with('#') || word.starts_with('＃')));
    let tags: Vec<String> = tags.iter().map(|tag| tag.trim_start_matches(['#', '＃']).to_string()).collect();
    (words.join(" ").chars().take(super::MAX_NOTE_CHARACTERS).collect(), normalized_tags(&tags))
}

pub(crate) fn normalized_tags(tags: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for tag in tags {
        let tag: String = tag.trim().trim_start_matches('#').trim().chars().take(MAX_TAG_CHARACTERS).collect();
        if !tag.is_empty() && !kept.iter().any(|kept| kept.eq_ignore_ascii_case(&tag)) && kept.len() < MAX_TAGS {
            kept.push(tag);
        }
    }
    kept
}
