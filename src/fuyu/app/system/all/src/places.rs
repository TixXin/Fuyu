use app_kernel::Kernel;
use app_system_base::{
    confine::Confine,
    place::{DataDir, Places},
};

use crate::trace::tracer;

pub(crate) fn places(kernel: &Kernel, data_dir: DataDir) -> Places {
    let places = Places::new(data_dir, tracer(kernel));
    if cfg!(test) {
        places
    } else {
        places.confined(Confine::here())
    }
}
