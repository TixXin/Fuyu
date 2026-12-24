mod fake;

use std::{
    future::Future,
    pin::pin,
    sync::{Arc, mpsc},
    task::{Context, Poll, Wake, Waker},
    thread::Thread,
    time::Duration,
};

use app_kernel::{Patience, Which, Why};
use fake::{World, echo, lock, plain};
use fuyu_api::{Caller, Frame, Inbound, SignalKind, Surface, UserAct, service};
use serde_json::json;

service! {
    pub trait Echo as EchoV1 = "echo/v1" {
        async fn say(String) -> serde_json::Value;
        state now -> u32;
    }
}

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    loop {
        if let Poll::Ready(done) = future.as_mut().poll(&mut Context::from_waker(&waker)) {
            return done;
        }
        std::thread::park();
    }
}

#[test]
fn everything_can_be_asked_from_a_thread_without_a_runtime() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let world = runtime.block_on(async { World::new() });
    world.fakes.script("echo", echo);
    world.fakes.script("state", || {
        plain(&["echo/v1"], |message, out| {
            if let Inbound::Start(_) = message {
                out.publish("echo/v1", "now", SignalKind::State, json!(4), None);
            }
            Ok(())
        })
    });
    let kernel = &world.kernel;
    wait(kernel.start(Which::All));
    let folder = world.package("@a/echo", "1.0.0", "echo", "provides = [\"echo/v1\"]");
    wait(kernel.install(folder, false, Patience::User)).unwrap();
    let service = kernel.service::<EchoV1>();
    assert!(wait(service.say(Caller::default(), "hi".into())).is_ok());
    assert!(wait(kernel.call("echo/v1", "say", b"1".to_vec(), Duration::from_secs(5))).is_ok());
    assert!(wait(kernel.render("@a/echo", Surface::page("p"), Frame::default())).is_ok());
    kernel.act("@a/echo", Surface::page("p"), UserAct::default());
    kernel.visible("@a/echo", Surface::page("p"), true);
    let folder = world.package("@a/state", "1.0.0", "state", "provides = [\"echo/v1\"]");
    wait(kernel.install(folder, false, Patience::User)).unwrap();
    kernel.choose("echo/v1", "@a/state").unwrap();
    let (tx, rx) = mpsc::channel();
    let listening = kernel
        .listen(EchoV1::now(), &(), move |now| {
            let _ = tx.send(now);
        })
        .unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(4));
    drop(listening);
    wait(kernel.turn_off("@a/echo", Why::User)).unwrap();
    wait(kernel.uninstall("@a/echo", false)).unwrap();
    wait(kernel.close());
    assert!(!lock(&world.news).is_empty());
}
