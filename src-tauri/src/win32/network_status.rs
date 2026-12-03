use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkCostType, NetworkInformation};

const ETHERNET: u32 = 6;

pub(crate) fn status() -> Option<(bool, Option<String>, Option<bool>)> {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        return Some((false, None, None));
    };
    let online = profile.GetNetworkConnectivityLevel().ok()? == NetworkConnectivityLevel::InternetAccess;
    let kind = if profile.IsWlanConnectionProfile().unwrap_or(false) {
        "wifi"
    } else if profile.IsWwanConnectionProfile().unwrap_or(false) {
        "cellular"
    } else if profile.NetworkAdapter().and_then(|adapter| adapter.IanaInterfaceType()).is_ok_and(|kind| kind == ETHERNET) {
        "ethernet"
    } else {
        "other"
    };
    let metered = profile.GetConnectionCost().ok().and_then(|cost| cost.NetworkCostType().ok()).map(|cost| cost == NetworkCostType::Fixed || cost == NetworkCostType::Variable);
    Some((online, online.then(|| kind.to_owned()), metered))
}
