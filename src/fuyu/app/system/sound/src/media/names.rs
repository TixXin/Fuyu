use std::collections::HashMap;

use fuyu_system_sound::media_session::Track;

use super::Found;

const UNNAMED: &str = "session";

#[derive(Debug, Clone)]
struct Known {
    id: String,
    app: String,
    key: u64,
    track: Track,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Names {
    known: Vec<Known>,
    given: HashMap<String, u32>,
}

impl Names {
    pub(super) fn assign(
        &mut self,
        found: &[Found],
        mut track_of: impl FnMut(u64) -> Track,
    ) -> Vec<String> {
        let mut ids: Vec<Option<String>> = vec![None; found.len()];
        for (one, id) in found.iter().zip(&mut ids) {
            *id = self.by_key(one).map(|known| known.id.clone());
        }
        let certain: Vec<&str> = found
            .iter()
            .zip(&ids)
            .filter(|(_, id)| id.is_some())
            .map(|(one, _)| one.app.as_str())
            .collect();
        let mut tracks = HashMap::new();
        for index in 0..found.len() {
            let app = &found[index].app;
            if ids[index].is_some() || certain.contains(&app.as_str()) {
                continue;
            }
            let twins = found.iter().filter(|one| one.app == *app).count();
            let before: Vec<&Known> = self.known.iter().filter(|one| one.app == *app).collect();
            ids[index] = match before.as_slice() {
                [] => None,
                [only] if twins == 1 => Some(only.id.clone()),
                _ => {
                    for one in found.iter().filter(|one| one.app == *app) {
                        tracks.entry(one.key).or_insert_with(|| track_of(one.key));
                    }
                    let track = tracks.get(&found[index].key);
                    let same_now = tracks_like(found, app, &tracks, track);
                    let mut same_before = before
                        .iter()
                        .filter(|one| Some(&one.track) == track && !one.track.title.is_empty());
                    match (same_now, same_before.next(), same_before.next()) {
                        (1, Some(one), None) => Some(one.id.clone()),
                        _ => None,
                    }
                }
            };
        }
        self.given
            .retain(|app, _| found.iter().any(|one| one.app == *app));
        let ids: Vec<String> = found
            .iter()
            .zip(ids)
            .map(|(one, id)| id.unwrap_or_else(|| self.fresh(&one.app)))
            .collect();
        self.known = found
            .iter()
            .zip(&ids)
            .map(|(one, id)| Known {
                id: id.clone(),
                app: one.app.clone(),
                key: one.key,
                track: self
                    .known
                    .iter()
                    .find(|known| known.id == *id)
                    .map(|known| known.track.clone())
                    .unwrap_or_default(),
            })
            .collect();
        ids
    }

    pub(super) fn remember(&mut self, id: &str, track: &Track) {
        if let Some(known) = self.known.iter_mut().find(|known| known.id == id) {
            known.track = track.clone();
        }
    }

    fn by_key(&self, found: &Found) -> Option<&Known> {
        self.known
            .iter()
            .find(|known| known.key == found.key && known.app == found.app)
    }

    fn fresh(&mut self, app: &str) -> String {
        let count = self.given.entry(app.to_owned()).or_default();
        *count += 1;
        let base = if app.is_empty() { UNNAMED } else { app };
        if *count == 1 {
            base.to_owned()
        } else {
            format!("{base}#{count}")
        }
    }
}

fn tracks_like(
    found: &[Found],
    app: &str,
    tracks: &HashMap<u64, Track>,
    track: Option<&Track>,
) -> usize {
    found
        .iter()
        .filter(|one| one.app == app && tracks.get(&one.key) == track)
        .count()
}
