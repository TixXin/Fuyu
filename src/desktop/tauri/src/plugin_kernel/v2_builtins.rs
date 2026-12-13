use std::path::Path;

use fuyu_kernel::plugin_kernel::v2_builtins as core;

use super::builtins::{catalog, read_config, read_disabled, write_config, write_switch, Builtin};

#[cfg(test)]
pub(crate) use core::{LOCAL_API_FILE, MARKER, MIGRATIONS, V2_STATE};
pub(crate) use core::{Migration, Plan};

pub(crate) fn off_without_grant(catalog: &[Builtin], migration: &Migration) -> bool {
    catalog.iter().any(|plugin| plugin.id == migration.v3 && plugin.default_off)
}

fn apply(plan: &Plan, plugins_file: &Path) -> Result<(), String> {
    if plan.disable {
        write_switch(plugins_file, plan.id, false).map_err(|error| error.to_string())?;
    }
    for (key, value) in &plan.config {
        write_config(plugins_file, plan.id, key, Some(value)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(crate) fn migrate(home: &Path, plugins_file: &Path) {
    let catalog = catalog();
    let mut touched = read_disabled(plugins_file);
    touched.extend(read_config(plugins_file).into_keys());
    core::migrate_with(
        home,
        plugins_file,
        &touched,
        |migration| off_without_grant(&catalog, migration),
        |plan| apply(plan, plugins_file),
    );
}

#[cfg(test)]
#[path = "v2_builtins_tests.rs"]
mod tests;
