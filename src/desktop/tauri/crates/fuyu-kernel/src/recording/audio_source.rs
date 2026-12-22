use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::JoinHandle,
    time::Duration,
};

use fuyu_platform::win32::{
    audio::AudioDevices,
    audio_capture::{AudioCapture, AudioSource},
    audio_outputs::default_output_id,
    com::ComApartment,
};

const RETRY: Duration = Duration::from_millis(500);

enum Signal {
    Stop,
    Lost(u64),
}

struct Link {
    id: u64,
    signals: Sender<Signal>,
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.signals.send(Signal::Lost(self.id));
    }
}

trait Input: Send + 'static {
    type Capture: Send;

    fn open(&mut self, link: Link) -> Result<Self::Capture, String>;

    fn device(&mut self) -> Option<String>;
}

struct Device<F> {
    source: AudioSource,
    on_packet: F,
}

impl<F> Input for Device<F>
where
    F: Fn(Vec<f32>, i64) + Clone + Send + 'static,
{
    type Capture = AudioCapture;

    fn open(&mut self, link: Link) -> Result<AudioCapture, String> {
        let on_packet = self.on_packet.clone();
        AudioCapture::start(self.source, move |samples, qpc| {
            let _link = &link;
            on_packet(samples, qpc);
        })
    }

    fn device(&mut self) -> Option<String> {
        if self.source != AudioSource::System {
            return None;
        }
        let _apartment = ComApartment::multithreaded().ok()?;
        let devices = AudioDevices::open().ok()?;
        default_output_id(&devices)
    }
}

struct Keeper<I: Input> {
    input: I,
    capture: Option<I::Capture>,
    device: Option<String>,
    id: u64,
    signals: Sender<Signal>,
}

impl<I: Input> Keeper<I> {
    fn open(&mut self) -> Result<(), String> {
        self.capture = None;
        self.id += 1;
        self.device = self.input.device();
        self.capture = Some(self.input.open(Link { id: self.id, signals: self.signals.clone() })?);
        Ok(())
    }

    fn is_stale(&mut self) -> bool {
        self.capture.is_none() || self.input.device().is_some_and(|device| self.device.as_ref() != Some(&device))
    }

    fn run(mut self, received: Receiver<Signal>, every: Duration) {
        loop {
            match received.recv_timeout(every) {
                Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Signal::Lost(id)) if id == self.id => self.capture = None,
                Ok(Signal::Lost(_)) => {}
                Err(RecvTimeoutError::Timeout) => {
                    if self.is_stale() {
                        let _ = self.open();
                    }
                }
            }
        }
    }
}

pub(super) struct Source {
    signals: Sender<Signal>,
    thread: Option<JoinHandle<()>>,
}

impl Source {
    pub(super) fn start<F>(source: AudioSource, on_packet: F) -> Result<Self, String>
    where
        F: Fn(Vec<f32>, i64) + Clone + Send + 'static,
    {
        Self::keep(Device { source, on_packet }, RETRY)
    }

    fn keep<I: Input>(input: I, every: Duration) -> Result<Self, String> {
        let (signals, received) = mpsc::channel();
        let mut keeper = Keeper { input, capture: None, device: None, id: 0, signals: signals.clone() };
        keeper.open()?;
        let thread = std::thread::Builder::new()
            .name("fuyu-recording-source".into())
            .spawn(move || keeper.run(received, every))
            .map_err(|error| error.to_string())?;
        Ok(Self { signals, thread: Some(thread) })
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.signals.send(Signal::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            mpsc::{self, Receiver, Sender},
            Arc, Mutex,
        },
        time::Duration,
    };

    use super::{Input, Link, Source};

    const EVERY: Duration = Duration::from_millis(10);
    const SOON: Duration = Duration::from_secs(5);

    struct Fake {
        opened: Sender<Link>,
        device: Arc<Mutex<Option<&'static str>>>,
    }

    impl Input for Fake {
        type Capture = ();

        fn open(&mut self, link: Link) -> Result<(), String> {
            if self.device.lock().unwrap().is_none() {
                return Err("no device".to_string());
            }
            self.opened.send(link).map_err(|error| error.to_string())
        }

        fn device(&mut self) -> Option<String> {
            self.device.lock().unwrap().map(str::to_string)
        }
    }

    fn fake(device: Option<&'static str>) -> (Fake, Receiver<Link>, Arc<Mutex<Option<&'static str>>>) {
        let (opened, links) = mpsc::channel();
        let device = Arc::new(Mutex::new(device));
        (Fake { opened, device: Arc::clone(&device) }, links, device)
    }

    #[test]
    fn a_headset_pulled_out_and_plugged_back_in_is_heard_again() {
        let (input, links, device) = fake(Some("headset"));
        let source = Source::keep(input, EVERY).unwrap();
        let first = links.recv_timeout(SOON).unwrap();
        *device.lock().unwrap() = None;
        drop(first);
        assert!(links.recv_timeout(EVERY * 10).is_err());
        *device.lock().unwrap() = Some("headset");
        let again = links.recv_timeout(SOON).unwrap();
        assert!(links.recv_timeout(EVERY * 10).is_err());
        drop(source);
        drop(again);
        assert!(links.recv_timeout(SOON).is_err());
    }

    #[test]
    fn the_sound_follows_the_output_the_user_switches_to() {
        let (input, links, device) = fake(Some("speakers"));
        let _source = Source::keep(input, EVERY).unwrap();
        let _first = links.recv_timeout(SOON).unwrap();
        *device.lock().unwrap() = Some("headset");
        let _second = links.recv_timeout(SOON).unwrap();
        assert!(links.recv_timeout(EVERY * 10).is_err());
    }

    #[test]
    fn a_device_that_is_missing_from_the_start_is_reported() {
        let (input, _links, _device) = fake(None);
        assert!(Source::keep(input, EVERY).is_err());
    }
}
