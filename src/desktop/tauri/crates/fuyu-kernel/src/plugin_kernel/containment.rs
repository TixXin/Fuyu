use std::{
    process::{Child, Command},
    sync::Arc,
    time::Duration,
};

use plugin_base::Containment;

use fuyu_platform::platform::{
    job::{self, Job},
    process_times,
};

use crate::system::command_flags::{CommandExt, CREATE_NO_WINDOW};

struct JobContainment;

impl Containment for JobContainment {
    fn prepare(&self, command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW | job::START_SUSPENDED);
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(command, 0);
    }

    fn adopt(&self, child: &Child) -> Result<Box<dyn Send>, String> {
        let job = Job::new()?;
        job.assign(child)?;
        job::resume(child.id())?;
        Ok(Box::new(job))
    }

    fn cpu_time(&self, process_id: u32) -> Option<Duration> {
        process_times::cpu_time_ms(process_id).map(Duration::from_millis)
    }

    fn read_operations(&self, process_id: u32) -> Option<u64> {
        process_times::read_operations(process_id)
    }
}

pub fn shared() -> Arc<dyn Containment> {
    Arc::new(JobContainment)
}
