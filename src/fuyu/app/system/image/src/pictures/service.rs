use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{Call, owner},
};
use fuyu_system_image::image::{IconOf, Image as Contract, Info, Made, Probe, Run, Thumbnail};

use super::Pictures;

const QUICK: Duration = Duration::from_secs(20);
const LONG: Duration = Duration::from_secs(60);

pub struct ImageService(pub Arc<Pictures>);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl ImageService {
    pub fn release(&self, owner: &str) {
        self.0.calls.release(owner);
        self.0.icon_calls.release(owner);
    }

    fn call<'a, T: Send + 'static>(
        &self,
        caller: &Caller,
        budget: Duration,
        work: impl FnOnce(&Pictures, &str, &Call) -> app_system_base::Result<T> + Send + 'static,
    ) -> Answer<'a, T> {
        let (pictures, who) = (Arc::clone(&self.0), owner(caller).to_owned());
        self.0.calls.run(owner(caller), budget, move |call| {
            work(&pictures, &who, &call)
        })
    }
}

impl Contract for ImageService {
    fn info(&self, caller: Caller, request: Probe) -> Answer<'_, Info> {
        self.call(&caller, QUICK, move |pictures, who, call| {
            pictures.info_for(who, request, call)
        })
    }

    fn run(&self, caller: Caller, request: Run) -> Answer<'_, Made> {
        self.call(&caller, LONG, move |pictures, who, call| {
            pictures.run_for(who, request, call)
        })
    }

    fn thumbnail(&self, caller: Caller, request: Thumbnail) -> Answer<'_, Made> {
        self.call(&caller, QUICK, move |pictures, who, call| {
            pictures.thumbnail_for(who, request, call)
        })
    }

    fn icon_of(&self, caller: Caller, request: IconOf) -> Answer<'_, Made> {
        let (pictures, who) = (Arc::clone(&self.0), owner(&caller).to_owned());
        self.0.icon_calls.run(owner(&caller), QUICK, move |call| {
            pictures.icon_of_for(&who, request, &call)
        })
    }
}
