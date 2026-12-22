use tokio::sync::watch;

#[derive(Default)]
pub(super) struct Turn(Option<watch::Receiver<()>>);

impl Turn {
    pub fn start(&mut self) -> watch::Sender<()> {
        let (done, running) = watch::channel(());
        self.0 = Some(running);
        done
    }

    pub fn running(&self) -> Option<watch::Receiver<()>> {
        self.0.clone().filter(|running| running.has_changed().is_ok())
    }
}

pub(super) struct Undo<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> Undo<F> {
    pub fn new(undo: F) -> Self {
        Self(Some(undo))
    }

    pub fn settled(mut self) {
        self.0 = None;
    }
}

impl<F: FnOnce()> Drop for Undo<F> {
    fn drop(&mut self) {
        if let Some(undo) = self.0.take() {
            undo();
        }
    }
}

pub(super) async fn finished(mut running: watch::Receiver<()>) {
    while running.changed().await.is_ok() {}
}
