mod desk;
mod file;

#[cfg(test)]
mod tests;

use std::{path::PathBuf, sync::Arc};

use app_kernel::{Did, Kernel};
use app_system_base::{
    Error, Result,
    flow::PerPlugin,
    place::{DataDir, Places},
    reply::{in_background, owner, reply},
    trace::{Touch, Tracer, What},
};
use futures::channel::{
    mpsc::{self, UnboundedReceiver, UnboundedSender},
    oneshot,
};
use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_capture::pin_window::{
    Annotate, Hide, Id, Listed, PinEvent, PinWindowV1, PinWindows, Say, Show, Shown, Update,
};

pub use desk::run;

type Answer<T> = oneshot::Sender<Result<T>>;

struct Picture {
    path: PathBuf,
    natural: (u32, u32),
}

enum Order {
    Show {
        plugin: String,
        request: Show,
        picture: Picture,
        answer: Answer<Shown>,
    },
    Update {
        plugin: String,
        request: Update,
        picture: Option<Picture>,
        answer: Answer<Shown>,
    },
    Close {
        plugin: String,
        id: String,
        answer: Answer<bool>,
    },
    Say {
        plugin: String,
        id: String,
        text: String,
        answer: Answer<()>,
    },
    Hide {
        plugin: String,
        hidden: bool,
        answer: Answer<()>,
    },
    Annotate {
        plugin: String,
        id: String,
        to: PathBuf,
        written: String,
        answer: Answer<()>,
    },
    List {
        plugin: String,
        answer: Answer<Listed>,
    },
    Release {
        plugin: String,
    },
    ScreensChanged,
}

#[derive(Clone)]
pub struct Pins {
    orders: UnboundedSender<Order>,
    sinks: PerPlugin<PinEvent>,
}

pub struct Inbox {
    orders: UnboundedReceiver<Order>,
    sinks: PerPlugin<PinEvent>,
}

pub fn wire() -> (Pins, Inbox) {
    let (sender, receiver) = mpsc::unbounded();
    let sinks = PerPlugin::default();
    (
        Pins {
            orders: sender,
            sinks: sinks.clone(),
        },
        Inbox {
            orders: receiver,
            sinks,
        },
    )
}

impl Pins {
    pub fn screens_changed(&self) {
        self.order(Order::ScreensChanged);
    }

    fn order(&self, order: Order) {
        drop(self.orders.unbounded_send(order));
    }

    async fn asked<T>(&self, order: impl FnOnce(Answer<T>) -> Order) -> Result<T> {
        let (answer, answered) = oneshot::channel();
        self.order(order(answer));
        answered
            .await
            .unwrap_or_else(|_| Err(Error::failed("there are no pin windows now")))
    }
}

struct Service {
    pins: Pins,
    places: Places,
}

impl Service {
    fn picture(
        &self,
        plugin: &str,
        written: &str,
    ) -> impl Future<Output = std::result::Result<Picture, Failure>> + Send + use<> {
        let (places, plugin, written) =
            (self.places.clone(), plugin.to_owned(), written.to_owned());
        in_background(move || {
            let path = places.follow(&plugin, &written, Touch::Read)?.path;
            let natural = file::measure(&path)?;
            Ok(Picture { path, natural })
        })
    }

    fn ask<'a, T: Send + 'a>(
        &self,
        order: impl FnOnce(Answer<T>) -> Order + Send + 'a,
    ) -> BoxFuture<'a, std::result::Result<T, Failure>> {
        let pins = self.pins.clone();
        Box::pin(async move { pins.asked(order).await.map_err(Failure::from) })
    }
}

impl PinWindows for Service {
    fn show(
        &self,
        caller: Caller,
        request: Show,
    ) -> BoxFuture<'_, std::result::Result<Shown, Failure>> {
        let (pins, plugin) = (self.pins.clone(), owner(&caller).to_owned());
        let reading = self.picture(&plugin, &request.path);
        Box::pin(async move {
            let picture = reading.await?;
            pins.asked(|answer| Order::Show {
                plugin,
                request,
                picture,
                answer,
            })
            .await
            .map_err(Failure::from)
        })
    }

    fn update(
        &self,
        caller: Caller,
        request: Update,
    ) -> BoxFuture<'_, std::result::Result<Shown, Failure>> {
        let (pins, plugin) = (self.pins.clone(), owner(&caller).to_owned());
        let reading = request
            .path
            .as_deref()
            .map(|path| self.picture(&plugin, path));
        Box::pin(async move {
            let picture = match reading {
                Some(reading) => Some(reading.await?),
                None => None,
            };
            pins.asked(|answer| Order::Update {
                plugin,
                request,
                picture,
                answer,
            })
            .await
            .map_err(Failure::from)
        })
    }

    fn close(
        &self,
        caller: Caller,
        request: Id,
    ) -> BoxFuture<'_, std::result::Result<bool, Failure>> {
        let plugin = owner(&caller).to_owned();
        self.ask(|answer| Order::Close {
            plugin,
            id: request.id,
            answer,
        })
    }

    fn say(&self, caller: Caller, request: Say) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        let plugin = owner(&caller).to_owned();
        self.ask(|answer| Order::Say {
            plugin,
            id: request.id,
            text: request.text,
            answer,
        })
    }

    fn hide(
        &self,
        caller: Caller,
        request: Hide,
    ) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        let plugin = owner(&caller).to_owned();
        self.ask(move |answer| Order::Hide {
            plugin,
            hidden: request.hidden,
            answer,
        })
    }

    fn annotate(
        &self,
        caller: Caller,
        request: Annotate,
    ) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        let plugin = owner(&caller).to_owned();
        match self.places.reach(&plugin, &request.to, Touch::Write) {
            Ok(place) => self.ask(|answer| Order::Annotate {
                plugin,
                id: request.id,
                to: place.path,
                written: request.to,
                answer,
            }),
            Err(error) => reply(Err(error)),
        }
    }

    fn list(&self, caller: Caller, (): ()) -> BoxFuture<'_, std::result::Result<Listed, Failure>> {
        let plugin = owner(&caller).to_owned();
        self.ask(|answer| Order::List { plugin, answer })
    }
}

fn tracer(kernel: &Kernel) -> Tracer {
    let trail = kernel.trail();
    Arc::new(move |trace| {
        if matches!(trace.what, What::OutsideFile) {
            let (did, what) = Did::outside(&trace.detail);
            trail.note(&trace.plugin, did, what);
        }
    })
}

pub fn serve(kernel: &Kernel, pins: Pins, data_dir: DataDir) -> std::result::Result<(), String> {
    let service = Arc::new(Service {
        pins: pins.clone(),
        places: Places::new(data_dir, tracer(kernel)),
    });
    let (released, sinks) = (pins.clone(), pins.sinks);
    kernel.system(
        "pin-window",
        move |plugin| {
            released.order(Order::Release {
                plugin: plugin.to_owned(),
            })
        },
        move |ctx| {
            ctx.provide::<PinWindowV1>(service)
                .own(PinWindowV1::events(), move |caller, (), out| {
                    sinks.listen(owner(&caller), out)
                })
                .by_user();
            Ok(())
        },
    )
}
