use super::*;

#[derive(Default)]
struct Delayed {
    before_start: Mutex<Option<Finished>>,
    active: Mutex<HashMap<String, Finished>>,
    limits: Mutex<Vec<Option<Duration>>>,
}

impl Speaker for Delayed {
    fn play(&self, request: Play, limit: Option<Duration>, finished: Finished) -> Result<()> {
        let pending = self.before_start.lock().unwrap().take();
        if let Some(start) = pending {
            start();
        }
        self.limits.lock().unwrap().push(limit);
        self.active.lock().unwrap().insert(request.id, finished);
        Ok(())
    }

    fn stop(&self, request: &Stop) {
        self.active.lock().unwrap().remove(&request.id);
    }
}

fn notice(repeat: u32) -> Notice {
    Notice::new("tea".into()).with_sound(Some(chime::ACK.into()))
        .with_volume(Some(0.35)).with_fade_in_ms(20_000).with_repeat(repeat)
}

#[test]
fn a_late_start_cleans_up_only_its_own_sound() {
    let dir = tempfile::tempdir().unwrap();
    let chime = Arc::new(Chime::new(dir.path().into()));
    let speaker = Arc::new(Delayed::default());
    drop(chime.audio.set(speaker.clone()));
    let key = "ring @a/rust tea";
    let canceled = chime.reserve(key);
    let late = chime.reserve(key);
    chime.ring_notice(canceled, notice(0));
    assert!(speaker.active.lock().unwrap().is_empty());
    let next = chime.clone();
    *speaker.before_start.lock().unwrap() = Some(Box::new(move || {
        next.ring_notice(next.reserve(key), notice(1));
    }));
    chime.ring_notice(late, notice(0));
    let current = chime.playing().now[key].clone();
    assert_eq!(speaker.active.lock().unwrap().len(), 1);
    assert!(speaker.active.lock().unwrap().contains_key(&current));
    assert_eq!(*speaker.limits.lock().unwrap(), [None, Some(LONGEST)]);
    chime.hush(key);
    assert!(speaker.active.lock().unwrap().is_empty());
}

#[test]
fn a_late_completion_cannot_forget_the_new_ring() {
    let dir = tempfile::tempdir().unwrap();
    let chime = Arc::new(Chime::new(dir.path().into()));
    let speaker = Arc::new(Delayed::default());
    drop(chime.audio.set(speaker.clone()));
    let key = "ring @a/node tea";
    let first = chime.reserve(key);
    let old = first.mark.clone();
    chime.ring_notice(first, notice(3));
    let finished = speaker.active.lock().unwrap().remove(&old).unwrap();
    let second = chime.reserve(key);
    chime.ring_notice(second.clone(), notice(1));
    finished();
    assert!(chime.current(&second));
    let finish = speaker.active.lock().unwrap().remove(&second.mark).unwrap();
    finish();
    assert!(chime.playing().now.is_empty());
    assert_eq!(*speaker.limits.lock().unwrap(), [Some(length(lookup(chime::ACK).unwrap().1) * 3), None]);
}
