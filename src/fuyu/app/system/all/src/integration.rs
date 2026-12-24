use std::{path::PathBuf, sync::Arc};

use app_kernel::Kernel;
use app_system_integration::{Schemes, Shell, ShellService};
use fuyu_system_integration::shell::ShellIntegrationV1;

use crate::trace::tracer;

pub fn integration(kernel: &Kernel, data_dir: PathBuf) -> Result<Shell, String> {
    let grants = kernel.grants();
    let schemes: Schemes = Arc::new(move |plugin| grants.open_schemes(plugin));
    #[cfg(windows)]
    let shell = Shell::system(data_dir, schemes, tracer(kernel), Default::default());
    #[cfg(not(windows))]
    let shell = Shell::system(data_dir, schemes, tracer(kernel));
    let service = Arc::new(ShellService(shell.clone()));
    let released = shell.clone();
    kernel.system(
        "shell-integration",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<ShellIntegrationV1>(service);
            Ok(())
        },
    )?;
    Ok(shell)
}
