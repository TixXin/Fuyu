use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::poll::Poller;
use app_system_machine::{
    device::{self, DeviceService, Devices},
    power::{self, Awakes, Change, PowerEvents, PowerService},
    process::{ProcessService, Processes},
};
use fuyu_system_machine::{device::DeviceV1, power::PowerV1, process::ProcessV1};

pub fn machine(kernel: &Kernel) -> Result<(), String> {
    let poller = Poller::default();
    devices(kernel, poller.clone())?;
    processes(kernel, poller.clone())?;
    power_events(kernel, poller)
}

fn processes(kernel: &Kernel, poller: Poller) -> Result<(), String> {
    let processes = Arc::new(Processes::new(crate::trace::tracer(kernel), poller));
    let released = Arc::clone(&processes);
    kernel.system(
        "process",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<ProcessV1>(Arc::new(ProcessService(Arc::clone(&processes))))
                .event(ProcessV1::exit(), move |_, watch, out| {
                    processes.watch_exit(watch, out)
                });
            Ok(())
        },
    )
}

fn devices(kernel: &Kernel, poller: Poller) -> Result<(), String> {
    let devices = Arc::new(Devices::new(Arc::new(device::System), poller));
    kernel.system(
        "device",
        |_| {},
        move |ctx| {
            let (in_use, caps, num) = (devices.clone(), devices.clone(), devices.clone());
            ctx.provide::<DeviceV1>(Arc::new(DeviceService(devices)))
                .state(DeviceV1::in_use(), move |_, (), out| {
                    in_use.watch_in_use(out)
                })
                .state(DeviceV1::caps_lock(), move |_, (), out| {
                    caps.watch_caps_lock(out)
                })
                .by_user()
                .state(DeviceV1::num_lock(), move |_, (), out| {
                    num.watch_num_lock(out)
                })
                .by_user();
            Ok(())
        },
    )
}

fn power_events(kernel: &Kernel, poller: Poller) -> Result<(), String> {
    #[cfg(windows)]
    let session = {
        drop(poller);
        power::System {
            messages: Default::default(),
        }
    };
    #[cfg(target_os = "macos")]
    let session = power::System { poller };
    let events = Arc::new(PowerEvents::new(Arc::new(session)));
    let awakes = Awakes::new(Arc::new(power::Requests));
    kernel.system(
        "power",
        |_| {},
        move |ctx| {
            let each = [
                (PowerV1::sleep(), Change::Sleep),
                (PowerV1::wake(), Change::Wake),
                (PowerV1::lock(), Change::Lock),
                (PowerV1::unlock(), Change::Unlock),
            ];
            let mut provided = ctx.provide::<PowerV1>(Arc::new(PowerService(Arc::clone(&events))));
            for (signal, change) in each {
                let events = Arc::clone(&events);
                provided = provided.event(signal, move |_, (), out| events.watch(change, out));
            }
            provided
                .own(PowerV1::awake(), move |caller, wish, out| {
                    awakes.watch(&caller, wish, out)
                })
                .state(PowerV1::source(), move |_, (), out| events.watch_source(out));
            Ok(())
        },
    )
}
