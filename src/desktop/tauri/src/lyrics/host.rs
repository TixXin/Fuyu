use std::path::Path;

use plugin_base::{host_service, ServeError};

use super::{Lyrics, LyricsQuery};

fn query_of(on: bool, query: LyricsQuery) -> Result<LyricsQuery, ServeError> {
    if !on {
        return Err(ServeError::new("inactive", "The music plugin is switched off."));
    }
    if query.title.trim().is_empty() {
        return Err(ServeError::bad_params("lyrics.lookup", "query.title must be a non-empty string"));
    }
    Ok(query)
}

#[host_service("lyrics.lookup")]
async fn lookup_for_host(query: LyricsQuery) -> Result<Option<Lyrics>, ServeError> {
    let query = query_of(crate::media_control::is_enabled(), query)?;
    let home = crate::home_dir::current().map(Path::to_path_buf).ok_or_else(|| "The data folder is not set up yet.".to_string());
    crate::lyrics::find_with_platform(query, home).await.map_err(|error| ServeError::new("failed", error))
}

#[cfg(test)]
mod tests {
    use super::query_of;
    use crate::lyrics::LyricsQuery;
    use plugin_base::ServeError;

    fn query(json: &str) -> LyricsQuery {
        serde_json::from_str(json).unwrap()
    }

    fn code<T>(result: Result<T, ServeError>) -> Option<String> {
        result.err().map(|error| error.code)
    }

    #[test]
    fn lookup_answers_inactive_while_the_music_plugin_is_off() {
        assert_eq!(code(query_of(false, query(r#"{"title":"Song"}"#))).as_deref(), Some("inactive"));
        assert_eq!(code(query_of(false, query(r#"{"title":""}"#))).as_deref(), Some("inactive"));
    }

    #[test]
    fn lookup_needs_a_title_that_is_not_blank() {
        assert_eq!(query_of(true, query(r#"{"title":" Song "}"#)).ok().map(|query| query.title).as_deref(), Some(" Song "));
        assert_eq!(code(query_of(true, query(r#"{"title":""}"#))).as_deref(), Some("bad-params"));
        assert_eq!(code(query_of(true, query(r#"{"title":" \n"}"#))).as_deref(), Some("bad-params"));
        let message = query_of(true, query(r#"{"title":""}"#)).err().map(|error| error.message).unwrap_or_default();
        assert!(message.starts_with("lyrics.lookup"));
    }

    #[test]
    fn lookup_takes_the_query_the_media_host_sends() {
        let sent = query(r#"{"title":"晴天","artist":"周杰伦","album":"","durationMs":269000,"folder":"","online":true,"chinese":true,"trackId":null,"sourceApp":null}"#);
        let taken = query_of(true, sent).unwrap();
        assert_eq!((taken.title.as_str(), taken.artist.as_str(), taken.duration_ms), ("晴天", "周杰伦", 269_000));
        assert!(taken.online && taken.chinese && !taken.apple_music);
        assert_eq!((taken.track_id, taken.source_app), (None, None));
    }

    #[test]
    fn the_lookup_method_is_registered_with_the_plugin_host() {
        let serve = plugin_base::Serve::registered().unwrap_or_default();
        assert!(serve.names().contains(&"lyrics.lookup"), "lyrics.lookup is not registered");
    }
}
