use plugin_base::{host_service, ServeError};
use serde::Serialize;

use crate::platform::{power_actions, radios};

use super::system_control::{app, check_write_permission, record_outcome, require_plugin_id};
use super::system_control_grants::{RateBucket, SystemControlAuditOutcome, SystemControlScope};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PowerAction {
    Lock,
    Sleep,
    DisplayOff,
}

impl PowerAction {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "lock" => Some(Self::Lock),
            "sleep" => Some(Self::Sleep),
            "displayOff" => Some(Self::DisplayOff),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Lock => "power:lock",
            Self::Sleep => "power:sleep",
            Self::DisplayOff => "power:displayOff",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostPowerResult {
    pub(super) done: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostRadios {
    pub(super) bluetooth: Option<bool>,
    pub(super) wifi: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostRect {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: u32,
    pub(super) height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostDisplay {
    pub(super) id: String,
    pub(super) name: Option<String>,
    pub(super) primary: bool,
    pub(super) bounds: HostRect,
    pub(super) work_area: HostRect,
    pub(super) scale_factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostDisplays {
    pub(super) displays: Vec<HostDisplay>,
}

#[host_service("systemControl.power")]
fn host_power(plugin_id: String, action: String) -> Result<HostPowerResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let action = PowerAction::parse(&action).ok_or_else(|| ServeError::new("bad-params", "power action is lock, sleep or displayOff."))?;
    check_write_permission(plugin_id, SystemControlScope::Power, action.label(), RateBucket::Discrete)?;
    let outcome = match action {
        PowerAction::Lock => power_actions::lock_screen(),
        PowerAction::Sleep => power_actions::sleep(),
        PowerAction::DisplayOff => power_actions::display_off(),
    };
    match outcome {
        Ok(()) => {
            record_outcome(plugin_id, SystemControlScope::Power, action.label(), SystemControlAuditOutcome::Succeeded);
            Ok(HostPowerResult { done: true })
        }
        Err(error) => {
            record_outcome(plugin_id, SystemControlScope::Power, action.label(), SystemControlAuditOutcome::Failed);
            Err(ServeError::new("failed", error))
        }
    }
}

fn radios_now() -> HostRadios {
    HostRadios { bluetooth: radios::bluetooth_on(), wifi: radios::wifi_on() }
}

#[host_service("systemControl.radios")]
fn host_radios() -> Result<HostRadios, ServeError> {
    Ok(radios_now())
}

#[host_service("systemControl.setRadio", timeout_ms = 20_000)]
fn host_set_radio(plugin_id: String, bluetooth: Option<bool>, wifi: Option<bool>) -> Result<HostRadios, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if bluetooth.is_none() && wifi.is_none() {
        return Err(ServeError::new("bad-params", "setRadio takes { bluetooth?, wifi? } with at least one of them."));
    }
    let changes = [("setRadio:bluetooth", bluetooth, radios::set_bluetooth as fn(bool) -> Result<(), String>), ("setRadio:wifi", wifi, radios::set_wifi)];
    for (label, wanted, set) in changes {
        let Some(on) = wanted else { continue };
        check_write_permission(plugin_id, SystemControlScope::Radio, label, RateBucket::Discrete)?;
        if let Err(error) = set(on) {
            record_outcome(plugin_id, SystemControlScope::Radio, label, SystemControlAuditOutcome::Failed);
            return Err(ServeError::new("failed", error));
        }
        record_outcome(plugin_id, SystemControlScope::Radio, label, SystemControlAuditOutcome::Succeeded);
    }
    Ok(radios_now())
}

#[host_service("systemControl.displays")]
fn host_displays() -> Result<HostDisplays, ServeError> {
    let app = app().ok_or_else(|| ServeError::new("not-ready", "Fuyu is still starting."))?;
    let monitors = app.available_monitors().map_err(|error| ServeError::new("failed", error.to_string()))?;
    let primary = app.primary_monitor().ok().flatten().map(|monitor| (*monitor.position(), *monitor.size()));
    let displays = monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let position = *monitor.position();
            let size = *monitor.size();
            let area = monitor.work_area();
            HostDisplay {
                id: format!("{index}:{}x{}@{},{}", size.width, size.height, position.x, position.y),
                name: monitor.name().cloned(),
                primary: primary == Some((position, size)),
                bounds: HostRect { x: position.x, y: position.y, width: size.width, height: size.height },
                work_area: HostRect { x: area.position.x, y: area.position.y, width: area.size.width, height: area.size.height },
                scale_factor: monitor.scale_factor(),
            }
        })
        .collect();
    Ok(HostDisplays { displays })
}
