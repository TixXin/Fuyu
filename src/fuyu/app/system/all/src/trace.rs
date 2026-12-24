use std::sync::Arc;

use app_kernel::{Did, Kernel};
use app_system_base::trace::{Tracer, What};

pub(crate) fn tracer(kernel: &Kernel) -> Tracer {
    let trail = kernel.trail();
    Arc::new(move |trace| {
        let did = match trace.what {
            What::OtherSecret => Did::OtherSecret,
            What::Program => Did::Program,
            What::OutsideFile => Did::OutsideFile,
            What::Domain => Did::Domain,
        };
        trail.note(&trace.plugin, did, &trace.detail);
    })
}
