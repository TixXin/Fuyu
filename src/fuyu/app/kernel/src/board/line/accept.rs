use std::sync::Arc;

use fuyu_api::{Point, Surface};
use serde_json::value::RawValue;

use crate::{board::{Board, LinePublisher, Publisher, Stored, Table}, lock};

struct Previous {
    key: (Arc<str>, Surface),
    run: u64,
    revision: u64,
}

impl Previous {
    fn matches(&self, item: &Stored) -> bool {
        self.run == item.run && self.revision == item.revision
    }
}

pub(crate) struct LineAcceptance {
    plugin: Arc<str>,
    run: u64,
    previous: Vec<Previous>,
    displaced: Vec<Previous>,
}

impl Board {
    pub(crate) fn accept_lines(
        &self, plugin: &Arc<str>, run: u64, posts: impl Fn(&Surface) -> bool,
    ) -> LineAcceptance {
        let first = (plugin.clone(), Surface::new(Point::Line, ""));
        let mut previous: Vec<_> = lock(&self.0).all.range(first..)
            .take_while(|((owner, at), _)| owner == plugin && at.point == Point::Line)
            .filter(|(_, item)| item.run < run)
            .map(|(key, item)| Previous {
                key: key.clone(), run: item.run, revision: item.revision,
            })
            .collect();
        previous.sort_by_key(|old| posts(&old.key.1));
        LineAcceptance { plugin: plugin.clone(), run, previous, displaced: Vec::new() }
    }
}

impl LineAcceptance {
    pub(in crate::board) fn make_room(
        &mut self, table: &mut Table, (plugin, at): &(Arc<str>, Surface), run: u64,
    ) -> bool {
        if plugin != &self.plugin || run != self.run || at.point != Point::Line {
            return false;
        }
        let Some(index) = self.previous.iter().position(|old| {
            table.all.get(&old.key).is_some_and(|item| old.matches(item))
        }) else { return false };
        let old = self.previous.remove(index);
        table.all.remove(&old.key);
        self.displaced.push(old);
        true
    }

    pub(crate) fn put(
        &mut self, board: &Board, surface: &Surface, content: Arc<RawValue>, by_user: bool,
        line: Option<Box<LinePublisher>>,
    ) -> Result<Option<u64>, (u64, String)> {
        let plugin = self.plugin.clone();
        let run = self.run;
        let publisher = Publisher { line, accepting: Some(self), ..Default::default() };
        let before = board.store(&plugin, surface, content, run, by_user, publisher)?;
        self.withdraw(surface);
        Ok(before)
    }

    pub(crate) fn withdraw(&mut self, surface: &Surface) -> Option<u64> {
        let index = self.displaced.iter().position(|old| old.key.1 == *surface)?;
        Some(self.displaced.remove(index).revision)
    }

    pub(crate) fn finish(self, board: &Board, keep: impl Fn(&Surface) -> bool) -> Vec<Surface> {
        let mut gone = board.drop_older_unless(&self.plugin, self.run, |at, item| {
            if at.point == Point::Line {
                !self.previous.iter().any(|old| old.key.1 == *at && old.matches(item))
            } else {
                keep(at)
            }
        });
        if !self.displaced.is_empty() {
            gone.extend(self.displaced.into_iter().map(|old| old.key.1));
            gone.sort_unstable();
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_api::{raw, view::{Line, Span}};

    #[test]
    fn neither_a_changed_revision_nor_a_changed_run_can_be_spent_by_the_snapshot() {
        for new_revision in [true, false] {
            let board = Board::default();
            let plugin: Arc<str> = "@sample/line".into();
            let [a, b, c, d] = ["a", "b", "c", "d"].map(|instance| {
                Surface::new(Point::Line, "progress").with_instance(Some(instance.into()))
            });
            let row: Arc<RawValue> = raw(&Line::new().with_spans(vec![Span::new("进度")])).unwrap().into();
            for at in [&a, &b] {
                board.put_line(&plugin, at, row.clone(), 1, false, None).unwrap();
            }
            let mut accepted = board.accept_lines(&plugin, 3, |_| false);
            if new_revision {
                board.put_line(&plugin, &a, row.clone(), 1, false, None).unwrap();
            } else {
                assert!(board.still(&plugin, &a, &row, 2, None));
            }
            let revision = board.at(Point::Line)[0].revision;
            assert!(board.put_line(&plugin, &c, row.clone(), 3, false, None).is_err());
            accepted.put(&board, &c, row.clone(), false, None).unwrap();
            assert!(accepted.put(&board, &d, row, false, None).is_err());
            assert_eq!(accepted.finish(&board, |_| false), [b]);
            let after = board.at(Point::Line);
            assert_eq!(after.len(), 2);
            assert_eq!((&after[0].surface, after[0].revision), (&a, revision));
            assert_eq!(after[1].surface, c);
        }
    }
}
