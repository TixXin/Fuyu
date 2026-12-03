use std::time::{Duration, Instant};

use super::instances::Running;

const RETRY: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Names {
    known: Vec<(u32, Option<String>, Instant)>,
}

impl Names {
    pub(super) fn label(
        &mut self,
        running: &[u32],
        now: Instant,
        mut read: impl FnMut(u32) -> Option<String>,
    ) -> Vec<Running> {
        self.known.retain(|(process_id, _, _)| running.contains(process_id));
        for process_id in running {
            match self.known.iter_mut().find(|(id, _, _)| id == process_id) {
                Some((_, name @ None, next)) if now >= *next => {
                    *name = read(*process_id);
                    *next = now + RETRY;
                }
                Some(_) => {}
                None => self.known.push((*process_id, read(*process_id), now + RETRY)),
            }
        }
        let names: Vec<Option<String>> = running
            .iter()
            .map(|process_id| {
                self.known
                    .iter()
                    .find(|(id, _, _)| id == process_id)
                    .and_then(|(_, name, _)| name.clone())
            })
            .collect();
        labels(running, &names)
    }
}

pub(super) fn labels(running: &[u32], names: &[Option<String>]) -> Vec<Running> {
    running
        .iter()
        .enumerate()
        .map(|(index, process_id)| {
            let ordinal = format!("#{}", index + 1);
            let account = match names.get(index).cloned().flatten() {
                Some(name) if names.iter().filter(|other| other.as_ref() == Some(&name)).count() > 1 => {
                    format!("{name} {ordinal}")
                }
                Some(name) => name,
                None => ordinal,
            };
            Running {
                process_id: *process_id,
                account,
            }
        })
        .collect()
}
