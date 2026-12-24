const MARKS: [&str; 2] = ["NCM-", "QQ-"];

pub(super) fn song_number(genres: impl IntoIterator<Item = String>) -> Option<String> {
    genres
        .into_iter()
        .map(|genre| genre.trim().to_owned())
        .find(|genre| {
            MARKS
                .iter()
                .find_map(|mark| genre.strip_prefix(mark))
                .is_some_and(|number| {
                    !number.is_empty() && number.chars().all(|one| one.is_ascii_alphanumeric())
                })
        })
}
