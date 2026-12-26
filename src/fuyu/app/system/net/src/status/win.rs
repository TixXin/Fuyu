use std::sync::Arc;

use app_system_base::{Result, flow::Latest, subscription::Subscription};
use fuyu_system_net::net::Status;
use windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkCostType, NetworkInformation,
};

pub(super) fn watch(latest: Arc<Latest<Status>>) -> Result<Subscription> {
    let changes = Arc::clone(&latest);
    let held = crate::proxy::watch_status(Arc::new(move || changes.publish_with(current)))?;
    latest.publish_with(current);
    Ok(held)
}

fn current() -> Option<Status> {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        return Some(Status {
            online: false,
            metered: None,
        });
    };
    let online =
        profile.GetNetworkConnectivityLevel().ok()? == NetworkConnectivityLevel::InternetAccess;
    let cost = profile
        .GetConnectionCost()
        .and_then(|cost| cost.NetworkCostType())
        .ok();
    let metered = cost.and_then(|kind| {
        if !online || kind == NetworkCostType::Unknown {
            None
        } else {
            Some(kind == NetworkCostType::Fixed || kind == NetworkCostType::Variable)
        }
    });
    Some(Status { online, metered })
}
