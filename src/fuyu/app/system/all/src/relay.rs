use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::events::Streams;
use app_system_relay::{Relay, RelayService, Setup, Shut};
use fuyu_system_relay::RelayV1;

pub fn relay(kernel: &Kernel, setup: Setup) -> Result<Relay, String> {
    let streams = Streams::default();
    let relay = Relay::open(setup, Arc::new(streams.clone()), Arc::new(Shut))?;
    let service = Arc::new(RelayService { relay: relay.clone(), streams });
    let released = relay.clone();
    kernel.system(
        "relay",
        move |plugin| released.release(plugin),
        move |ctx| {
            let (asking, telling, going) = (service.clone(), service.clone(), service.clone());
            ctx.provide::<RelayV1>(service)
                .own(RelayV1::asked(), move |caller, (), out| asking.asked(caller, out))
                .own(RelayV1::told(), move |caller, (), out| telling.told(caller, out))
                .own(RelayV1::gone(), move |caller, (), out| going.gone(caller, out));
            Ok(())
        },
    )?;
    Ok(relay)
}
