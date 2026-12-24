use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{owner, within_time},
};
use fuyu_system_image::image::{
    IconOf, Image as Contract, Info, Made, Probe, Run, Thumbnail,
};

use super::Pictures;

const QUICK: Duration = Duration::from_secs(20);
const LONG: Duration = Duration::from_secs(60);

pub struct ImageService(pub Arc<Pictures>);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl ImageService {
    fn call<'a, T: Send + 'static>(
        &self,
        caller: &Caller,
        budget: Duration,
        work: impl FnOnce(&Pictures, &str) -> app_system_base::Result<T> + Send + 'static,
    ) -> Answer<'a, T> {
        let (pictures, who) = (Arc::clone(&self.0), owner(caller).to_owned());
        within_time(budget, move || work(&pictures, &who))
    }
}

impl Contract for ImageService {
    fn info(&self, caller: Caller, request: Probe) -> Answer<'_, Info> {
        self.call(&caller, QUICK, move |pictures, who| {
            pictures.info(who, request)
        })
    }

    fn run(&self, caller: Caller, request: Run) -> Answer<'_, Made> {
        self.call(&caller, LONG, move |pictures, who| {
            pictures.run(who, request)
        })
    }

    fn thumbnail(&self, caller: Caller, request: Thumbnail) -> Answer<'_, Made> {
        self.call(&caller, QUICK, move |pictures, who| {
            pictures.thumbnail(who, request)
        })
    }

    fn icon_of(&self, caller: Caller, request: IconOf) -> Answer<'_, Made> {
        self.call(&caller, QUICK, move |pictures, who| {
            pictures.icon_of(who, request)
        })
    }
}
