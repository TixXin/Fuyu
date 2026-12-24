use std::{
    net::TcpListener,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use app_system_base::{Error, Result};
use hyper::{server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::{
    runtime,
    sync::{Semaphore, oneshot},
    task::JoinSet,
};

use super::{HttpServer, answer::answer};

const CONNECTIONS: usize = 128;
const HEADERS_WITHIN: Duration = Duration::from_secs(10);
const HEADERS_AT_MOST: usize = 64 * 1024;
const LAST_WRITES: Duration = Duration::from_secs(1);
const CLOSES_WITHIN: Duration = Duration::from_secs(2);

pub(super) struct Listening {
    stop: oneshot::Sender<()>,
    closed: mpsc::Receiver<()>,
}

impl Listening {
    pub fn start(server: HttpServer, listener: TcpListener, port: u16) -> Result<Self> {
        let failed = |error: std::io::Error| Error::failed(error.to_string());
        let runtime = runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(failed)?;
        let (stop, stopped) = oneshot::channel();
        let (gone, closed) = mpsc::channel();
        thread::Builder::new()
            .name("fuyu-http".into())
            .spawn(move || runtime.block_on(serve(server, listener, port, stopped, gone)))
            .map_err(failed)?;
        Ok(Self { stop, closed })
    }

    pub fn stop(self) {
        let _ = self.stop.send(());
        let _ = self.closed.recv_timeout(CLOSES_WITHIN);
    }
}

async fn serve(
    server: HttpServer,
    listener: TcpListener,
    port: u16,
    mut stopped: oneshot::Receiver<()>,
    gone: mpsc::Sender<()>,
) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    let room = Arc::new(Semaphore::new(CONNECTIONS));
    let mut open = JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut stopped => break,
            Some(_) = open.join_next() => {}
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let Ok(place) = Arc::clone(&room).try_acquire_owned() else {
                    continue;
                };
                let server = server.clone();
                let service = service_fn(move |request| answer(server.clone(), port, request));
                let connection = http1::Builder::new()
                    .keep_alive(false)
                    .timer(TokioTimer::new())
                    .header_read_timeout(HEADERS_WITHIN)
                    .max_buf_size(HEADERS_AT_MOST)
                    .serve_connection(TokioIo::new(stream), service);
                open.spawn(async move {
                    let _ = connection.await;
                    drop(place);
                });
            }
        }
    }
    drop(listener);
    let _ = gone.send(());
    let _ = tokio::time::timeout(LAST_WRITES, async {
        while open.join_next().await.is_some() {}
    })
    .await;
}
