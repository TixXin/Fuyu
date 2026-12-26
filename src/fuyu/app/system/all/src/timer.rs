use std::{path::PathBuf, sync::Arc};

use app_kernel::Kernel;
use app_system_base::{
    clock::SystemClock,
    events::Streams,
    timer::{DueSink, Setup, Timer, TimerService},
};
use fuyu_system_base::timer::TimerV1;

pub fn timer(kernel: &Kernel, file: PathBuf, due: Arc<dyn DueSink>) -> Result<Arc<Timer>, String> {
    let streams = Streams::default();
    let setup = Setup {
        file: Some(file),
        clock: Arc::new(SystemClock),
        events: Arc::new(streams.clone()),
        due,
        threaded: true,
        #[cfg(windows)]
        messages: Some(Default::default()),
    };
    let timer = Arc::new(Timer::excluding(setup, kernel.disabled_plugins()));
    let service = Arc::new(TimerService {
        timer: Arc::clone(&timer),
        streams,
        sleep: Arc::new(|time| Box::pin(tokio::time::sleep(time))),
    });
    let released = Arc::clone(&timer);
    kernel.system_with_result(
        "timer",
        move |plugin| released.release(plugin).map_err(|error| error.to_string()),
        move |ctx| {
            let (ringing, pressed, moved) = (service.clone(), service.clone(), service.clone());
            ctx.provide::<TimerV1>(service)
                .own(TimerV1::due(), move |caller, (), out| {
                    ringing.due(caller, out)
                })
                .own(TimerV1::acted(), move |caller, (), out| {
                    pressed.acted(caller, out)
                })
                .by_user()
                .own(TimerV1::clock(), move |caller, (), out| {
                    moved.clock(caller, out)
                });
            Ok(())
        },
    )?;
    Ok(timer)
}
