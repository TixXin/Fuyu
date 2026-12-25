use fuyu_plugin::Cx;
use fuyu_system_base::timer::TimerV1;
use fuyu_system_sound::media_session::MediaSessionV1;

use crate::Act;
use crate::cover::{DRAWN_MS, fetch, release};

const MOST: usize = 12;

#[derive(Debug, Default)]
pub struct Gallery {
    asked: Vec<String>,
    held: Vec<(String, u64)>,
}

impl Gallery {
    pub fn shown(&self, key: &str) -> Option<u64> {
        self.held.iter().find(|(held, _)| held == key).map(|(_, blob)| *blob)
    }

    pub fn follow(&mut self, wanted: &[(String, String)], cx: &mut Cx<Act>) {
        let wanted = &wanted[..wanted.len().min(MOST)];
        let is_wanted = |key: &String| wanted.iter().any(|(_, one)| one == key);
        self.asked.retain(is_wanted);
        let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held).into_iter().partition(|(key, _)| is_wanted(key));
        self.held = keep;
        for (_, blob) in gone {
            release(blob, DRAWN_MS, cx);
        }
        for (id, key) in wanted {
            if self.asked.contains(key) {
                continue;
            }
            self.asked.push(key.clone());
            let key = key.clone();
            cx.run(fetch(cx.service::<MediaSessionV1>(), cx.service::<TimerV1>(), id.clone()), move |blob| Act::Pictured(key, blob));
        }
    }

    pub fn found(&mut self, key: String, blob: Option<u64>, cx: &mut Cx<Act>) {
        let Some(blob) = blob else { return };
        if self.asked.contains(&key) && self.shown(&key).is_none() {
            self.held.push((key, blob));
        } else {
            release(blob, 0, cx);
        }
    }
}
