use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Instant,
};

use app_system_base::{Error, Result};
use fuyu_system_capture::{
    pick::{LongShot, Opened, SAVE, Shot, What},
    screen::{Rect, Source},
};

use super::{Order, Picks};
use crate::{
    long::{LEAD, Progress, Roll, Steer, TICK, Wheel},
    screen::{Picture, encode},
};

const SMALLEST: i32 = 16;
const MOST_DOTS: i64 = 40_000_000;

impl Picks {
    pub fn scrolling(&self, wheel: Arc<dyn Wheel>) {
        drop(self.wheel.set(wheel));
    }

    pub fn long(&self, owner: &str, request: LongShot) -> Result<Opened> {
        let area = request.area;
        if area.width < SMALLEST || area.height < SMALLEST || i64::from(area.width) * i64::from(area.height) > MOST_DOTS {
            return Err(Error::invalid("that area cannot be scrolled"));
        }
        let Some(me) = self.me.upgrade() else { return Err(Error::failed("the screen is closing")) };
        let session = self.reserve(owner)?;
        let (steer, orders) = mpsc::channel();
        {
            let mut state = self.lock();
            let Some(active) = state.of(session) else { return Ok(Opened::new(session)) };
            active.long = Some(Arc::new(steer));
            active.wants_escape = true;
        }
        self.grab_escape(session);
        {
            let mut state = self.lock();
            let Some(steer) = state.of(session).and_then(|active| active.long.as_ref()) else {
                return Ok(Opened::new(session));
            };
            self.stage.order(Order::Long { session, area, ear: self.ear(session), live: Arc::downgrade(steer) });
        }
        let work = move || me.roll(session, area, &orders);
        if let Err(error) = thread::Builder::new().name("fuyu-long".into()).spawn(work) {
            self.over(session, What::failed(error.to_string(), false));
        }
        Ok(Opened::new(session))
    }

    fn grab(&self, area: Rect) -> Option<Picture> {
        self.screens.take(&Source::Region(area)).ok().map(|(_, picture)| picture)
    }

    fn show(&self, session: u64, progress: Progress) {
        if self.lock().of(session).is_some() {
            self.stage.order(Order::Progress { session, progress: Box::new(progress) });
        }
    }

    fn over(&self, session: u64, what: What) {
        self.over_with_blob(session, what, None);
    }

    fn over_with_blob(&self, session: u64, what: What, orphan: Option<(&str, u64)>) {
        let Some(ended) = self.end(session) else {
            if let Some((owner, blob)) = orphan {
                self.blobs.remove(owner, blob);
            }
            return;
        };
        let sent = self.tell(&ended.owner, session, what);
        drop(ended);
        if !sent && let Some((owner, blob)) = orphan {
            self.blobs.remove(owner, blob);
        }
        self.stage.order(Order::Close { session });
    }

    fn roll(&self, session: u64, area: Rect, orders: &Receiver<Steer>) {
        thread::sleep(LEAD);
        if self.lock().of(session).is_none() {
            return;
        }
        let Some(mut roll) = self.grab(area).and_then(Roll::new) else {
            self.over(session, What::failed("the area could not be read".to_owned(), false));
            return;
        };
        self.show(session, roll.progress(true));
        let centre = (area.x + area.width / 2, area.y + area.height / 2);
        let started = Instant::now();
        let save = loop {
            match orders.recv_timeout(TICK) {
                Ok(Steer::Toggle) => self.show(session, roll.toggle()),
                Ok(Steer::Turn) => {
                    if let Some(progress) = roll.turn() {
                        self.show(session, progress);
                    }
                }
                Ok(Steer::Copy) => break false,
                Ok(Steer::Save) => break true,
                Ok(Steer::Cancel) => {
                    self.over(session, What::Cancelled);
                    return;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) if roll.full() => continue,
                Err(RecvTimeoutError::Timeout) => {
                    let Some(frame) = self.grab(area) else { continue };
                    let mut tick = roll.frame(started.elapsed(), frame);
                    if let Some(amount) = tick.wheel
                        && let Some(wheel) = self.wheel.get()
                        && !wheel.scroll(centre, amount, roll.progress(false).sideways)
                    {
                        tick.progress = Some(roll.barred());
                    }
                    if let Some(progress) = tick.progress {
                        self.show(session, progress);
                    }
                }
            }
        };
        self.hand_over(session, area, save, roll.finish());
    }

    fn hand_over(&self, session: u64, area: Rect, save: bool, picture: Picture) {
        let Some(owner) = self.lock().of(session).map(|active| active.owner.clone()) else { return };
        self.stage.order(Order::Close { session });
        let blob = encode(&picture).and_then(|png| self.blobs.put(&owner, png));
        let blob = match blob {
            Ok(blob) => blob,
            Err(error) => {
                self.over(session, What::failed(error.message, false));
                return;
            }
        };
        let middle = (area.x + area.width / 2, area.y + area.height / 2);
        let display = self.screens.displays().ok().and_then(|found| {
            let holds = |bounds: Rect| middle.0 >= bounds.x && middle.0 < bounds.x + bounds.width && middle.1 >= bounds.y && middle.1 < bounds.y + bounds.height;
            found.displays.into_iter().find(|display| holds(display.bounds)).map(|display| display.id)
        });
        let shot = Shot::new(blob, area, display.unwrap_or_default()).with_window(None);
        let what = if save { What::button(SAVE.to_owned(), shot) } else { What::Done(shot) };
        self.over_with_blob(session, what, Some((&owner, blob)));
    }
}
