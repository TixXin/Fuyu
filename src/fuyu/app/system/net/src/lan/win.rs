use std::{net::Ipv4Addr, slice};

use app_system_base::{Error, Result};
use fuyu_system_net::lan::Card;
use windows::{
    Win32::{
        Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, NO_ERROR},
        NetworkManagement::{
            IpHelper::{
                GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
                GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
                IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
            },
            Ndis::IfOperStatusUp,
        },
        Networking::WinSock::{AF_INET, SOCKADDR_IN},
        System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW},
    },
    core::PWSTR,
};

use super::cards::{Found, card, is_virtual};

const TRIES: usize = 5;

pub fn host() -> String {
    let mut text = [0u16; 256];
    let mut length = text.len() as u32;
    let name = PWSTR(text.as_mut_ptr());
    let known = unsafe { GetComputerNameExW(ComputerNameDnsHostname, Some(name), &mut length) };
    if known.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&text[..text.len().min(length as usize)])
}

pub fn cards() -> Result<Vec<Card>> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024_u32;
    for _ in 0..TRIES {
        let mut buffer = vec![0_u64; (size as usize).div_ceil(8)];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let code = unsafe {
            GetAdaptersAddresses(u32::from(AF_INET.0), flags, None, Some(first), &mut size)
        };
        if code == NO_ERROR.0 {
            return Ok(unsafe { read(first) });
        }
        if code == ERROR_NO_DATA.0 {
            return Ok(Vec::new());
        }
        if code != ERROR_BUFFER_OVERFLOW.0 {
            break;
        }
    }
    Err(Error::failed("the network cards could not be read"))
}

unsafe fn read(first: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<Card> {
    let mut found = Vec::new();
    let mut next = first;
    while let Some(adapter) = unsafe { next.as_ref() } {
        next = adapter.Next;
        if adapter.OperStatus != IfOperStatusUp {
            continue;
        }
        let internal = adapter.IfType == IF_TYPE_SOFTWARE_LOOPBACK;
        let physical = matches!(adapter.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211);
        if !internal && !physical {
            continue;
        }
        let name = unsafe { adapter.FriendlyName.to_string() }.unwrap_or_default();
        let description = unsafe { adapter.Description.to_string() }.unwrap_or_default();
        if !internal && (is_virtual(&name) || is_virtual(&description)) {
            continue;
        }
        let length = (adapter.PhysicalAddressLength as usize).min(adapter.PhysicalAddress.len());
        let mut address = adapter.FirstUnicastAddress;
        while let Some(one) = unsafe { address.as_ref() } {
            address = one.Next;
            let bytes = usize::try_from(one.Address.iSockaddrLength).unwrap_or(0);
            if one.Address.lpSockaddr.is_null() || bytes < size_of::<SOCKADDR_IN>() {
                continue;
            }
            let place = unsafe { &*one.Address.lpSockaddr.cast::<SOCKADDR_IN>() };
            if place.sin_family != AF_INET {
                continue;
            }
            let octets =
                unsafe { slice::from_raw_parts((&raw const place.sin_addr).cast::<u8>(), 4) };
            let host = u32::MAX
                .checked_shr(one.OnLinkPrefixLength.into())
                .unwrap_or(0);
            found.push(card(Found {
                name: name.clone(),
                address: Ipv4Addr::new(octets[0], octets[1], octets[2], octets[3]),
                netmask: Ipv4Addr::from(!host),
                mac: adapter.PhysicalAddress[..length].to_vec(),
                internal,
            }));
        }
    }
    found
}
