use std::collections::BTreeMap;

use fuyu_contracts_agents::{Session, jump};
use fuyu_system_relay::Ancestor;

const ORCA: [&str; 3] = ["ORCA_AGENT_SESSION_ID", "ORCA_PANE_KEY", "ORCA_TERMINAL_HANDLE"];

pub fn place(sessions: &mut [Session], id: &str, ancestors: &[Ancestor], env: &BTreeMap<String, String>) {
    let processes = ancestors.iter().map(|one| jump::Proc::new().with_pid(one.pid).with_name(one.name.clone()).with_started(one.started));
    let env = jump::ENV.iter().filter_map(|name| Some(((*name).to_owned(), env.get(*name)?.clone())));
    let host = jump::Host::new().with_processes(processes.collect()).with_env(env.collect());
    if !host.is_empty()
        && let Some(session) = sessions.iter_mut().find(|one| one.id == id)
    {
        session.host = host;
    }
}

pub fn in_orca(session: &Session) -> bool {
    ORCA.iter().any(|name| session.host.env.get(*name).is_some_and(|value| !value.is_empty()))
}
