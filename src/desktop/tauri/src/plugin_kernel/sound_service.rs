pub(crate) use fuyu_kernel::plugin_kernel::sound_service::{play_with, HostSoundPlayed};
use fuyu_kernel::plugin_kernel::sound_service::{local_pack_summaries_in, HostSoundPackSummary};
use plugin_base::{host_service, ServeError};

use crate::kernel::{self, outlet};

pub(crate) fn play_from_host(name: String, pack: Option<String>, volume: Option<f32>) -> Result<HostSoundPlayed, ServeError> {
    let quiet = outlet::paused() || kernel::shell::game_quiet();
    let home = crate::home_dir::current();
    play_with(
        home,
        &name,
        pack.as_deref(),
        volume,
        quiet,
        crate::platform::sound::play_file,
        crate::platform::sound::play_bytes,
    )
}

#[host_service("sounds.packs")]
fn host_sound_packs() -> Vec<HostSoundPackSummary> {
    crate::home_dir::current().map(local_pack_summaries_in).unwrap_or_default()
}
