use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_machine::volumes::Volume;

use super::{Bays, Report};

const ELSEWHERE: &str = "watch /Volumes with fs/v1 on a Mac";

pub struct System;

impl Bays for System {
    fn external(&self) -> Result<Vec<Volume>> {
        Err(Error::unsupported(ELSEWHERE))
    }

    fn watch(&self, _: Report) -> Result<Subscription> {
        Err(Error::unsupported(ELSEWHERE))
    }
}
