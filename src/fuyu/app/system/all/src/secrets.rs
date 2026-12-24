use std::{path::Path, sync::Arc};

use app_kernel::Kernel;
use app_system_machine::secrets::{Secrets, SecretsService, System};
use fuyu_system_machine::secrets::SecretsV1;

use crate::trace::tracer;

pub fn secrets(kernel: &Kernel, home: &Path, space: &str) -> Result<Secrets, String> {
    let secrets = Secrets::new(Arc::new(System), home, space, tracer(kernel));
    let service = Arc::new(SecretsService(secrets.clone()));
    let held = secrets.clone();
    kernel.system(
        "secrets",
        |_| {},
        move |ctx| {
            ctx.provide::<SecretsV1>(service);
            ctx.forget(move |plugin| held.purge(plugin).map_err(|error| error.to_string()));
            Ok(())
        },
    )?;
    Ok(secrets)
}
