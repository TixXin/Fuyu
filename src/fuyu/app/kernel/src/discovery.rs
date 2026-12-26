use crate::{Holder, Kernel, Status, Why, lock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServicePhase {
    Missing,
    Off,
    Starting,
    Ready,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub provider: Option<String>,
    pub phase: ServicePhase,
}

impl Kernel {
    pub fn resolve_services(&self, names: &[String]) -> Vec<Service> {
        let system: Vec<_> = {
            let systems = lock(&self.0.systems);
            names.iter().map(|name| systems.wires.contains_key(name.as_str())).collect()
        };
        let book = lock(&self.0.book);
        names.iter().zip(system).map(|(name, built_in)| {
            let status = |provider, phase| Service { name: name.clone(), provider, phase };
            if built_in {
                return status(Some("fuyu".to_owned()), ServicePhase::Ready);
            }
            let (id, selected) = match book.roster.holder(name, self.0.falls_back(name)) {
                Holder::Nobody => return status(None, ServicePhase::Missing),
                Holder::Vacant { was } => (was, false),
                Holder::Plugin(id) => (id, true),
            };
            let package = book.packages.get(id.as_str());
            if !package.is_some_and(|p| p.manifest.provides.contains(name)) {
                return status(None, ServicePhase::Missing);
            }
            let phase = match book.units.get(id.as_str()).map(|u| lock(&u.status).clone()) {
                Some(Status::Broken { .. } | Status::Waiting { .. } |
                    Status::Off { why: Some(Why::Faults { .. }) }) => ServicePhase::Failed,
                Some(Status::Idle | Status::Running) if selected => ServicePhase::Ready,
                Some(Status::Starting | Status::Updating | Status::Off { why: None }) if selected => ServicePhase::Starting,
                _ => ServicePhase::Off,
            };
            status(Some(id), phase)
        }).collect()
    }
}
