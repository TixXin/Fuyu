use std::{path::PathBuf, sync::Arc};

use app_kernel::Kernel;
use app_system_base::Error;
use app_system_integration::{Declared, Remember, Shell, ShellService};
use fuyu_system_integration::shell::ShellIntegrationV1;

use crate::trace::tracer;

const NAME: &str = "shell-integration";

fn associations(kernel: &Kernel, shell: Shell) -> Shell {
    let weak = kernel.downgrade();
    let declared: Declared = Arc::new(move |owner, ext| {
        let Some(kernel) = weak.upgrade() else { return false };
        if let Some(ext) = ext {
            return kernel.command_for_file(&format!("file{ext}"))
                .is_some_and(|(plugin, _)| plugin.as_ref() == owner);
        }
        kernel.commands().iter().filter(|item| item.plugin.as_ref() == owner).any(|item| {
            item.command.opens_links.iter().any(|path| {
                kernel.command_for_link(&format!("fuyu://{path}"))
                    .is_some_and(|(plugin, _)| plugin.as_ref() == owner)
            })
        })
    });
    let book = kernel.ledger();
    let remember: Remember = Arc::new(move |plugin, ext, command| {
        book.owe(plugin, NAME, ext, true, command.into()).map_err(|e| Error::failed(e.to_string()))
    });
    shell.with_associations(declared, remember)
}

pub fn integration(kernel: &Kernel, data_dir: PathBuf) -> Result<Shell, String> {
    #[cfg(windows)]
    let shell = Shell::system(data_dir, tracer(kernel), Default::default());
    #[cfg(not(windows))]
    let shell = Shell::system(data_dir, tracer(kernel));
    let shell = associations(kernel, shell);
    let undo = shell.clone();
    let service = Arc::new(ShellService(shell.clone()));
    let released = shell.clone();
    kernel.system(
        NAME,
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.undoes(move |_, ext, how| {
                let command = how.as_str().ok_or_else(|| "invalid file association".to_owned())?;
                undo.undo_association(ext, command).map_err(|e| e.to_string())
            });
            ctx.provide::<ShellIntegrationV1>(service);
            Ok(())
        },
    )?;
    Ok(shell)
}

pub fn withdraw_unfit_associations(kernel: &Kernel, shell: &Shell) -> Result<(), String> {
    let book = kernel.ledger();
    for (plugin, ext) in book.owing(NAME) {
        if shell.withdraw_unfit_association(&ext).is_ok_and(|withdrawn| withdrawn) {
            book.settle(&plugin, NAME, &ext).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}
