use std::sync::Arc;

use fuyu_api::Failure;

use super::stale;
use crate::{Running, lock, unit::{Ask, Msg, Question, Queued, Turn, Unit}};

fn assemble(texts: Vec<String>) -> Vec<u8> {
    let mut batch = String::with_capacity(texts.iter().map(|text| text.len() + 1).sum::<usize>() + 1);
    for text in texts {
        batch.push(if batch.is_empty() { '[' } else { ',' });
        batch.push_str(&text);
    }
    batch.push(']');
    batch.into_bytes()
}

impl Unit {
    pub(in crate::unit) fn deliver_batch(
        &mut self,
        copy: Arc<dyn Running>,
        turn: Turn,
        mut texts: Vec<String>,
        options: Vec<(usize, u64, Ask)>,
    ) {
        if options.is_empty() {
            if !texts.is_empty() {
                self.turn = Some(turn);
                copy.turn(texts.len() as u32, assemble(texts));
            }
            return;
        }
        let shared = Arc::clone(&self.shared);
        let mut refused = Vec::new();
        let book = lock(&shared.book);
        let gate = book.units.get(&self.id).map(|unit| unit.gate.clone());
        let commits = gate.as_ref().ok_or_else(stale).and_then(|gate| gate.options.read());
        for (index, id, ask) in options {
            let Question::SettingsOptions(request) = &ask.question else { unreachable!() };
            let check = request.check_unit(self, &book).and_then(|_| {
                if ask.reply.is_closed() {
                    return Err(Failure::new(Failure::CANCELLED, "settings query cancelled"));
                }
                if ask.since.elapsed() >= shared.limits.ask {
                    return Err(Failure::new(Failure::TIMEOUT, "settings query timed out"));
                }
                if request.query.values.is_empty() {
                    return Ok(());
                }
                commits.as_ref().map_err(Clone::clone)?.check(request, Some(self))
            });
            match check {
                Ok(()) => self.sent(id, Queued::Ask(ask)),
                Err(failure) => {
                    texts[index].clear();
                    refused.push((ask.reply, failure));
                }
            }
        }
        drop(book);
        texts.retain(|text| !text.is_empty());
        let count = texts.len() as u32;
        if count > 0 {
            let batch = assemble(texts);
            self.turn = Some(turn);
            drop(commits);
            copy.turn(count, batch);
        } else {
            drop(commits);
            if !self.queue.is_empty() {
                let _ = self.tx.send(Msg::Nudge);
            }
        }
        for (reply, failure) in refused {
            let _ = reply.send(Err(failure));
        }
    }
}
