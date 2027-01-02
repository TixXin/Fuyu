use std::{
    collections::HashMap,
    ffi::OsString,
    io::{BufRead, BufReader, Error, Result},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use app_kernel::{Ending, Fault, Hears};

use crate::{
    dying::Dying,
    frame::{
        ANSWER, BYE, ENDED, Frame, GONE, HELLO, LOAD, LOG, OPENED, OVERSIZE, PIECE, STOP, TURN,
    },
    leftover::{Alive, SLOW, wait_over},
    lock,
    serve::{Gone, Hello, Load, Reopen, Why},
};

pub type Note = Arc<dyn Fn(String) + Send + Sync>;
pub type Lost = Box<dyn Fn(Vec<Arc<str>>) + Send + Sync>;

struct Seat {
    plugin: Arc<str>,
    hears: Arc<dyn Hears>,
    turning: bool,
}

struct Out {
    frame: Frame,
    flushed: Option<mpsc::SyncSender<()>>,
}

pub struct Lane {
    alone: bool,
    down: mpsc::Sender<Out>,
    greeted: Mutex<Option<Reopen>>,
    seats: Mutex<HashMap<u32, Seat>>,
    parted: Mutex<HashMap<u32, Arc<dyn Hears>>>,
    alive: Mutex<HashMap<u32, Alive>>,
    child: Mutex<Option<Child>>,
    touched: Mutex<Instant>,
    dead: AtomicBool,
    recycled: AtomicBool,
    dying: Arc<Dying>,
    lost: Lost,
    logs: mpsc::Sender<(Arc<dyn Hears>, String)>,
}

fn command(program: &Path, args: &[OsString]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn thread(name: &str, work: impl FnOnce() + Send + 'static) -> Result<()> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .map(drop)
}

pub(crate) fn fault(why: Why) -> Fault {
    match why {
        Why::Code => Fault::Code,
        Why::Endless => Fault::Endless,
        Why::Memory => Fault::Memory,
        Why::Oversize => Fault::Oversize,
        Why::Load => Fault::Load,
    }
}

impl Lane {
    pub fn open(
        program: &Path,
        args: &[OsString],
        hello: &Hello,
        alone: bool,
        note: Note,
        lost: Lost,
        dying: Arc<Dying>,
    ) -> Result<Arc<Self>> {
        let mut child = command(program, args).spawn()?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(mut input), Some(output), Some(errors)) = pipes else {
            return Err(Error::other("the plugin process has no pipes"));
        };
        let (down, queue) = mpsc::channel::<Out>();
        thread("sandbox-down", move || {
            while let Ok(out) = queue.recv() {
                let last = out.frame.op == BYE;
                let wrote = out.frame.write(&mut input);
                if let Some(flushed) = out.flushed {
                    let _ = flushed.try_send(());
                }
                if wrote.is_err() || last {
                    break;
                }
            }
        })?;
        thread("sandbox-errors", move || {
            for line in BufReader::new(errors).lines().map_while(Result::ok) {
                note(line);
            }
        })?;
        let (logs, lines) = mpsc::channel::<(Arc<dyn Hears>, String)>();
        thread("sandbox-logs", move || {
            while let Ok((hears, line)) = lines.recv() {
                hears.log(line);
            }
        })?;
        let lane = Arc::new(Self {
            alone,
            down,
            greeted: Mutex::default(),
            seats: Mutex::default(),
            parted: Mutex::default(),
            alive: Mutex::default(),
            child: Mutex::new(Some(child)),
            touched: Mutex::new(Instant::now()),
            dead: AtomicBool::new(false),
            recycled: AtomicBool::new(false),
            dying,
            lost,
            logs,
        });
        lane.greet(hello);
        let reader = Arc::clone(&lane);
        thread("sandbox-up", move || {
            let mut output = BufReader::new(output);
            while let Ok(frame) = Frame::read(&mut output) {
                reader.receive(frame);
            }
            reader.die();
        })?;
        Ok(lane)
    }

    pub fn greet(&self, hello: &Hello) {
        lock(&self.greeted).clone_from(&hello.reopen);
        self.send(HELLO, 0, serde_json::to_vec(hello).unwrap_or_default());
    }

    pub fn greet_sync(&self, hello: &Hello, limit: Duration) {
        lock(&self.greeted).clone_from(&hello.reopen);
        self.send_sync(
            HELLO,
            0,
            serde_json::to_vec(hello).unwrap_or_default(),
            limit,
        );
    }

    #[cfg(test)]
    pub fn greeted(&self) -> Option<Reopen> {
        lock(&self.greeted).clone()
    }

    pub fn dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }

    pub fn load(
        &self,
        copy: u32,
        plugin: &Arc<str>,
        load: &Load,
        hears: Arc<dyn Hears>,
        alive: Alive,
    ) {
        let mut active = lock(&self.alive);
        let seat = Seat {
            plugin: Arc::clone(plugin),
            hears,
            turning: false,
        };
        if self.dead() {
            drop(active);
            self.tell(vec![seat]);
            return;
        }
        active.insert(copy, alive);
        lock(&self.seats).insert(copy, seat);
        self.send(LOAD, copy, serde_json::to_vec(load).unwrap_or_default());
    }

    fn send(&self, op: u8, copy: u32, bytes: Vec<u8>) {
        drop(self.down.send(Out {
            frame: Frame::new(op, copy, bytes),
            flushed: None,
        }));
    }

    fn send_sync(&self, op: u8, copy: u32, bytes: Vec<u8>, limit: Duration) {
        let (tx, rx) = mpsc::sync_channel(1);
        let out = Out {
            frame: Frame::new(op, copy, bytes),
            flushed: Some(tx),
        };
        if self.down.send(out).is_ok() {
            let _ = rx.recv_timeout(limit);
        }
    }

    pub fn turn(&self, copy: u32, messages: u32, batch: &[u8]) {
        let Some(()) = lock(&self.seats)
            .get_mut(&copy)
            .map(|seat| seat.turning = true)
        else {
            return;
        };
        let mut bytes = Vec::with_capacity(batch.len() + 4);
        bytes.extend_from_slice(&messages.to_le_bytes());
        bytes.extend_from_slice(batch);
        self.send(TURN, copy, bytes);
    }

    pub fn stop(&self, copy: u32) {
        if let Some(seat) = lock(&self.seats).remove(&copy) {
            lock(&self.parted).insert(copy, seat.hears);
            self.send(STOP, copy, Vec::new());
        }
    }

    pub fn touch(&self) {
        *lock(&self.touched) = Instant::now();
    }

    pub fn unused_for(&self, length: Duration) -> bool {
        lock(&self.alive).is_empty() && lock(&self.touched).elapsed() > length
    }

    fn receive(&self, frame: Frame) {
        let copy = frame.copy;
        if frame.op == ENDED {
            lock(&self.alive).remove(&copy);
            lock(&self.parted).remove(&copy);
            return;
        }
        if frame.op == OPENED {
            let seated = lock(&self.seats).get(&copy).map(|seat| Arc::clone(&seat.hears));
            if let Some(hears) = seated.or_else(|| lock(&self.parted).get(&copy).cloned()) {
                hears.opened(String::from_utf8_lossy(&frame.bytes).into_owned());
            }
            return;
        }
        let hears = {
            let mut seats = lock(&self.seats);
            let Some(seat) = seats.get_mut(&copy) else {
                return;
            };
            if frame.op == ANSWER {
                seat.turning = false;
            }
            Arc::clone(&seat.hears)
        };
        match frame.op {
            PIECE => hears.answer(frame.bytes, false),
            ANSWER => hears.answer(frame.bytes, true),
            LOG => {
                let line = String::from_utf8_lossy(&frame.bytes).into_owned();
                drop(self.logs.send((hears, line)));
            }
            GONE | OVERSIZE => {
                let gone = if frame.op == OVERSIZE {
                    Gone::new(Why::Oversize, frame.oversize("one part of its answer"))
                } else {
                    serde_json::from_slice(&frame.bytes)
                        .unwrap_or_else(|error| Gone::new(Why::Code, error.to_string()))
                };
                self.stop(copy);
                hears.ended(Ending::Fault {
                    fault: fault(gone.why),
                    detail: gone.detail,
                });
            }
            _ => {}
        }
    }

    fn die(&self) {
        if self.dead.swap(true, Ordering::SeqCst) {
            return;
        }
        self.reap(false);
        let seats = self.vacate();
        if !self.recycled.load(Ordering::SeqCst) {
            let suspects = seats.iter().filter(|seat| seat.turning);
            (self.lost)(suspects.map(|seat| Arc::clone(&seat.plugin)).collect());
        }
        self.tell(seats);
    }

    fn reap(&self, politely: bool) {
        if let Some(mut child) = lock(&self.child).take() {
            if !politely {
                drop(child.kill());
            }
            let active = std::mem::take(&mut *lock(&self.alive));
            self.dying.see_off(child, politely, active);
        }
    }

    fn vacate(&self) -> Vec<Seat> {
        lock(&self.parted).clear();
        lock(&self.seats).drain().map(|(_, seat)| seat).collect()
    }

    fn tell(&self, seats: Vec<Seat>) {
        let recycled = self.recycled.load(Ordering::SeqCst);
        for seat in seats {
            seat.hears.ended(Ending::ProcessLost {
                running: seat.turning && !recycled,
                alone: self.alone,
            });
        }
    }

    pub fn kill(&self) {
        self.die();
    }

    pub fn recycle(&self) {
        self.recycled.store(true, Ordering::SeqCst);
        self.die();
    }

    pub fn close(&self) {
        if self.dead.swap(true, Ordering::SeqCst) {
            return;
        }
        self.send_sync(BYE, 0, Vec::new(), Duration::from_millis(500));
        self.reap(true);
        self.vacate();
    }
}

pub struct Copy {
    lane: Weak<Lane>,
    copy: u32,
    leaving: Box<dyn Fn() + Send + Sync>,
    stuck: Box<dyn Fn() + Send + Sync>,
    stopped: AtomicBool,
    gone: tokio::sync::watch::Receiver<()>,
}

impl Copy {
    pub fn new(
        lane: &Arc<Lane>,
        copy: u32,
        leaving: Box<dyn Fn() + Send + Sync>,
        stuck: Box<dyn Fn() + Send + Sync>,
        gone: tokio::sync::watch::Receiver<()>,
    ) -> Self {
        Self {
            lane: Arc::downgrade(lane),
            copy,
            leaving,
            stuck,
            stopped: AtomicBool::new(false),
            gone,
        }
    }
}

impl app_kernel::Running for Copy {
    fn turn(&self, messages: u32, batch: Vec<u8>) {
        if let Some(lane) = self.lane.upgrade() {
            lane.turn(self.copy, messages, &batch);
        }
    }

    fn stop(&self) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        (self.leaving)();
        if let Some(lane) = self.lane.upgrade() {
            lane.stop(self.copy);
        }
    }

    fn stopped(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            let gone = wait_over(self.gone.clone());
            tokio::pin!(gone);
            if tokio::time::timeout(SLOW, &mut gone).await.is_err() {
                if let Some(lane) = self.lane.upgrade()
                    && self.gone.has_changed().is_ok()
                    && !lane.dead()
                {
                    (self.stuck)();
                    lane.recycle();
                }
                gone.await;
            }
        })
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        app_kernel::Running::stop(self);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use crate::leftover::Leftovers;

    use super::*;

    struct Silent(Mutex<Vec<Ending>>);

    impl Hears for Silent {
        fn answer(&self, _: Vec<u8>, _: bool) {}
        fn log(&self, _: String) {}
        fn opened(&self, _: String) {}
        fn ended(&self, ending: Ending) {
            lock(&self.0).push(ending);
        }
    }

    fn dummy_load() -> Load {
        Load {
            code: "none.wasm".into(),
            data: "none".into(),
            memory_mb: 1,
            tape: None,
        }
    }

    #[test]
    fn loading_into_a_dead_or_closed_lane_does_not_report_the_process_loss_again() {
        let (prog, args): (&str, Vec<OsString>) = if cfg!(windows) {
            ("cmd", vec!["/c".into(), "exit".into(), "0".into()])
        } else {
            ("true", Vec::new())
        };
        let losses = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&losses);
        let lane = Lane::open(
            Path::new(prog),
            &args,
            &Hello::default(),
            false,
            Arc::new(|_| {}),
            Box::new(move |_| {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
            Arc::default(),
        )
        .unwrap();
        let began = Instant::now();
        while losses.load(Ordering::SeqCst) == 0 && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(lane.dead());
        assert_eq!(losses.load(Ordering::SeqCst), 1);

        let leftovers = Leftovers::new(Duration::from_secs(3));
        let hears = Arc::new(Silent(Mutex::default()));
        let plugin: Arc<str> = "@a/one".into();
        let alive = leftovers.born(&plugin, 1, &lane);
        lane.load(1, &plugin, &dummy_load(), hears.clone(), alive);
        assert_eq!(losses.load(Ordering::SeqCst), 1);
        assert_eq!(lock(&hears.0).len(), 1);

        let (stay, stay_args): (&str, Vec<OsString>) = if cfg!(windows) {
            ("ping", vec!["-n".into(), "5".into(), "127.0.0.1".into()])
        } else {
            ("sleep", vec!["5".into()])
        };
        let closed_losses = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&closed_losses);
        let closing = Lane::open(
            Path::new(stay),
            &stay_args,
            &Hello::default(),
            false,
            Arc::new(|_| {}),
            Box::new(move |_| {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
            Arc::default(),
        )
        .unwrap();
        closing.close();
        let alive = leftovers.born(&plugin, 2, &closing);
        let hears = Arc::new(Silent(Mutex::default()));
        closing.load(2, &plugin, &dummy_load(), hears.clone(), alive);
        assert_eq!(closed_losses.load(Ordering::SeqCst), 0);
        assert_eq!(lock(&hears.0).len(), 1);
    }
}
