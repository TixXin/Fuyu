use std::sync::Arc;

use app_kernel::{Did, Kernel};
use app_system_base::trace::{Tracer, What};

pub(crate) fn tracer(kernel: &Kernel) -> Tracer {
    let trail = kernel.trail();
    Arc::new(move |trace| {
        let detail = trace.detail.as_str();
        let (did, what) = match trace.what {
            What::OtherSecret | What::Lent => (Did::OtherSecret, detail),
            What::Clipboard => (Did::Clipboard, detail),
            What::Program => (Did::Program, detail),
            What::OutsideFile => Did::outside(detail),
            What::Domain => (Did::Domain, detail),
        };
        trail.note(&trace.plugin, did, what);
    })
}
