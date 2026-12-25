use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use fuyu_system_sound::audio::Volume;

const POLL_WITHOUT_EVENTS: Duration = Duration::from_millis(100);
const REOPEN_WITHOUT_DEVICE: Duration = Duration::from_secs(5);
const SETTLE: Duration = Duration::from_millis(300);

pub enum Message {
    Level(Volume),
    Device,
    Stop,
}

pub trait Outputs {
    type Followed;

    fn open(&self, messages: &Sender<Message>) -> Option<Self::Followed>;
    fn read(&self, followed: &Self::Followed) -> Option<Volume>;
    fn tells(&self, followed: &Self::Followed) -> bool;
}

pub fn follow_outputs<O: Outputs>(
    outputs: &O,
    watching: bool,
    messages: &Sender<Message>,
    inbox: &Receiver<Message>,
    report: &mut impl FnMut(Volume),
    ready: impl FnOnce(),
) {
    let mut followed = outputs.open(messages);
    let first = followed.as_ref().and_then(|it| outputs.read(it));
    let mut gone = first.is_none();
    let mut losing: Option<Instant> = None;
    report(first.unwrap_or(Volume::UNAVAILABLE));
    ready();
    loop {
        let wait = match &followed {
            _ if losing.is_some() => {
                losing.map(|until| until.saturating_duration_since(Instant::now()))
            }
            Some(it) if !outputs.tells(it) => Some(POLL_WITHOUT_EVENTS),
            _ if !watching => Some(REOPEN_WITHOUT_DEVICE),
            _ => None,
        };
        let message = match wait {
            Some(wait) => inbox.recv_timeout(wait),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Message::Level(reading)) => {
                if followed.is_some() {
                    (gone, losing) = (false, None);
                    report(reading);
                }
                continue;
            }
            Ok(Message::Device) => followed = outputs.open(messages),
            Err(RecvTimeoutError::Timeout) => {
                if followed.is_none() || !watching || losing.is_some() {
                    followed = outputs.open(messages);
                }
            }
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
        }
        match followed.as_ref().and_then(|it| outputs.read(it)) {
            Some(now) => {
                (gone, losing) = (false, None);
                report(now);
            }
            None if gone => {}
            None => {
                let until = *losing.get_or_insert_with(|| Instant::now() + SETTLE);
                if Instant::now() >= until {
                    (gone, losing) = (true, None);
                    report(Volume::UNAVAILABLE);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        collections::VecDeque,
        sync::mpsc::{self, channel},
        thread,
    };

    use super::*;

    const LOUD: Volume = Volume {
        level: 0.5,
        muted: false,
        unavailable: false,
    };

    struct Fake {
        next: RefCell<VecDeque<Option<Volume>>>,
        last: Option<Volume>,
    }

    impl Outputs for Fake {
        type Followed = Volume;

        fn open(&self, _: &Sender<Message>) -> Option<Volume> {
            self.next.borrow_mut().pop_front().unwrap_or(self.last)
        }

        fn read(&self, followed: &Volume) -> Option<Volume> {
            Some(*followed).filter(|volume| !volume.unavailable)
        }

        fn tells(&self, _: &Volume) -> bool {
            true
        }
    }

    fn watched(
        opened: &[Option<Volume>],
        last: Option<Volume>,
        act: impl FnOnce(&Sender<Message>, &mpsc::Receiver<Volume>) + Send,
    ) -> Vec<Volume> {
        let (messages, inbox) = channel();
        let (said, heard) = channel();
        let outputs = Fake {
            next: RefCell::new(opened.iter().copied().collect()),
            last,
        };
        thread::scope(|scope| {
            let sender = messages.clone();
            let acting = scope.spawn(move || {
                act(&sender, &heard);
                sender.send(Message::Stop).unwrap();
                heard
            });
            let mut report = |volume| {
                let _ = said.send(volume);
            };
            follow_outputs(&outputs, true, &messages, &inbox, &mut report, || {});
            acting.join().unwrap().try_iter().collect()
        })
    }

    fn next(heard: &mpsc::Receiver<Volume>) -> Volume {
        heard.recv_timeout(Duration::from_secs(20)).unwrap()
    }

    #[test]
    fn no_output_is_said_once_at_the_start_and_an_output_that_comes_is_read() {
        let left = watched(&[None, None, Some(LOUD)], Some(LOUD), |messages, heard| {
            assert_eq!(next(heard), Volume::UNAVAILABLE);
            messages.send(Message::Level(LOUD)).unwrap();
            messages.send(Message::Device).unwrap();
            messages.send(Message::Device).unwrap();
            assert_eq!(next(heard), LOUD);
        });
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn an_output_that_goes_away_is_said_once_and_not_for_a_short_gap() {
        let left = watched(&[Some(LOUD), None, Some(LOUD)], None, |messages, heard| {
            assert_eq!(next(heard), LOUD);
            messages.send(Message::Device).unwrap();
            messages.send(Message::Device).unwrap();
            assert_eq!(next(heard), LOUD, "the gap is not told");
            messages.send(Message::Device).unwrap();
            messages.send(Message::Device).unwrap();
            assert_eq!(next(heard), Volume::UNAVAILABLE);
            messages.send(Message::Device).unwrap();
        });
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn an_output_without_volume_control_counts_as_none() {
        let left = watched(&[Some(Volume::UNAVAILABLE)], None, |_, heard| {
            assert_eq!(next(heard), Volume::UNAVAILABLE);
        });
        assert!(left.is_empty(), "{left:?}");
    }
}
