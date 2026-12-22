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

pub(super) async fn finished(mut running: watch::Receiver<()>) {
    while running.changed().await.is_ok() {}
}
