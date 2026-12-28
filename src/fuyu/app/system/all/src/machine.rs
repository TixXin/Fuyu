use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{poll::Poller, reply::owner};
use app_system_machine::{
    device::{self, DeviceService, Devices},
    power::{self, Awakes, Change, PowerEvents, PowerService},
    process::{ProcessService, Processes},
    sysinfo::{self, Sysinfo, SysinfoService},
    volumes::{self, Bays, VolumesService},
};
use fuyu_system_machine::{
    device::DeviceV1, power::PowerV1, process::ProcessV1, sysinfo::SysinfoV1,
    volumes::VolumesV1,
};

pub fn machine(kernel: &Kernel) -> Result<(), String> {
    let poller = Poller::default();
    devices(kernel, poller.clone())?;
    processes(kernel, poller.clone())?;
    #[cfg(windows)]
    {
        let messages = Arc::default();
        busyness(
            kernel,
            sysinfo::System::new(Arc::clone(&messages), poller.clone()),
        )?;
        power_events(
            kernel,
            power::System {
                messages: Arc::clone(&messages),
            },
            poller,
        )?;
        drives(kernel, Arc::new(volumes::System { messages }))
    }
    #[cfg(target_os = "macos")]
    {
        busyness(kernel, sysinfo::System)?;
        power_events(
            kernel,
            power::System {
                poller: poller.clone(),
            },
            poller,
        )?;
        drives(kernel, Arc::new(volumes::System))
    }
}

fn drives(kernel: &Kernel, bays: Arc<dyn Bays>) -> Result<(), String> {
    kernel.system(
        "volumes",
        |_| {},
        move |ctx| {
            ctx.provide::<VolumesV1>(Arc::new(VolumesService(Arc::clone(&bays))))
                .event(VolumesV1::changed(), move |_, (), out| {
                    volumes::watch(Arc::clone(&bays), out)
                });
            Ok(())
        },
    )
}

fn busyness(kernel: &Kernel, meter: sysinfo::System) -> Result<(), String> {
    let sysinfo = Arc::new(Sysinfo::new(Arc::new(meter)));
    kernel.system(
        "sysinfo",
        |_| {},
        move |ctx| {
            ctx.provide::<SysinfoV1>(Arc::new(SysinfoService(Arc::clone(&sysinfo))))
                .state(SysinfoV1::displays_awake(), move |_, (), out| sysinfo.watch_displays(out));
            Ok(())
        },
    )
}

fn processes(kernel: &Kernel, poller: Poller) -> Result<(), String> {
    let processes = Arc::new(Processes::new(crate::trace::tracer(kernel), poller));
    let released = Arc::clone(&processes);
    kernel.system(
        "process",
        move |plugin| released.release(plugin),
        move |ctx| {
            let kept = Arc::clone(&processes);
            ctx.provide::<ProcessV1>(Arc::new(ProcessService(Arc::clone(&processes))))
                .event(ProcessV1::exit(), move |_, watch, out| {
                    processes.watch_exit(watch, out)
                })
                .own(ProcessV1::said(), move |caller, follow, out| {
                    kept.follow(owner(&caller), follow, out)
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
            let peripherals = devices.clone();
            ctx.provide::<DeviceV1>(Arc::new(DeviceService(devices)))
                .state(DeviceV1::peripherals(), move |_, (), out| {
                    peripherals.watch_peripherals(out)
                })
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

fn power_events(kernel: &Kernel, session: power::System, poller: Poller) -> Result<(), String> {
    let events = Arc::new(PowerEvents::with_poller(Arc::new(session), poller));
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
            let idle = Arc::clone(&events);
            provided
                .own(PowerV1::awake(), move |caller, wish, out| {
                    awakes.watch(&caller, wish, out)
                })
                .state(PowerV1::idle(), move |_, after, out| {
                    idle.watch_idle(after, out)
                })
                .state(PowerV1::source(), move |_, (), out| events.watch_source(out));
            Ok(())
        },
    )
}
