use fuyu_plugin::Cx;
use fuyu_system_data::fs::FsV1;

use crate::{
    desk::{Act, Desk},
    harness::{Harness, Known},
    hook::first_line,
    map, sessions,
};

impl<H: Harness> Desk<H> {
    pub(crate) fn learn(&mut self, id: &str, cx: &mut Cx<Act>) {
        let about = self.sessions.iter().find(|one| one.id == id).map(|one| (one.record.clone(), one.link.clone()));
        let (record, link) = about.unwrap_or_default();
        if !H::KNOWS || record.is_empty() || !map::add(&mut self.learning, id) {
            return;
        }
        let (fs, id) = (cx.service::<FsV1>(), id.to_owned());
        let asked = link.clone();
        let read = async move {
            let mut known = H::known(fs.clone(), record).await;
            let called = if asked.is_empty() { String::new() } else { H::called(fs, asked).await };
            if !called.trim().is_empty() {
                known.title = called;
            }
            known
        };
        cx.run(read, move |known| Act::Known { id, known, link });
    }

    pub(crate) fn learned(&mut self, id: &str, known: &Known, link: &str) {
        let Some(session) = self.sessions.iter_mut().find(|one| one.id == id) else { return };
        if !known.title.trim().is_empty() && session.link == link {
            session.title = first_line(&known.title, sessions::TITLE);
        }
        if !known.model.is_empty() {
            let bare = session.facts.first().and_then(|fact| fact.split_once(" · ")).map(|(model, _)| model);
            if bare != Some(known.model.as_str()) {
                session.facts = vec![known.model.clone()];
            }
            session.context_used = known.context_used;
            session.context_window = known.context_window;
            if known.speed > 0 {
                session.speed = known.speed;
            }
        }
    }
}
