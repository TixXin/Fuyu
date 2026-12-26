use std::{collections::HashMap, ffi::CStr, net::Ipv4Addr, ptr};

use app_system_base::{Error, Result};
use fuyu_system_net::lan::Card;

use super::cards::{Found, card};

pub fn host() -> String {
    let mut text = [0_u8; 256];
    let known = unsafe { libc::gethostname(text.as_mut_ptr().cast(), text.len() - 1) };
    if known != 0 {
        return String::new();
    }
    let name = CStr::from_bytes_until_nul(&text).unwrap_or_default();
    name.to_string_lossy().into_owned()
}

struct List(*mut libc::ifaddrs);

impl Drop for List {
    fn drop(&mut self) {
        unsafe { libc::freeifaddrs(self.0) };
    }
}

pub fn cards() -> Result<Vec<Card>> {
    let mut first = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        return Err(Error::failed("the network cards could not be read"));
    }
    let list = List(first);
    let up = libc::IFF_UP | libc::IFF_RUNNING;
    let mut macs: HashMap<String, Vec<u8>> = HashMap::new();
    let mut found = Vec::new();
    let mut next: *const libc::ifaddrs = list.0;
    while let Some(entry) = unsafe { next.as_ref() } {
        next = entry.ifa_next;
        if entry.ifa_addr.is_null() || entry.ifa_flags as i32 & up != up {
            continue;
        }
        let name = unsafe { CStr::from_ptr(entry.ifa_name) };
        let name = name.to_string_lossy().into_owned();
        match i32::from(unsafe { (*entry.ifa_addr).sa_family }) {
            libc::AF_LINK => {
                macs.insert(name, unsafe { mac(entry.ifa_addr.cast()) });
            }
            libc::AF_INET => found.push(Found {
                name,
                address: unsafe { address(entry.ifa_addr) },
                netmask: unsafe { address(entry.ifa_netmask) },
                mac: Vec::new(),
                internal: entry.ifa_flags as i32 & libc::IFF_LOOPBACK != 0,
            }),
            _ => {}
        }
    }
    let known = found.into_iter().map(|mut one| {
        one.mac = macs.get(&one.name).cloned().unwrap_or_default();
        card(one)
    });
    Ok(known.collect())
}

unsafe fn address(at: *const libc::sockaddr) -> Ipv4Addr {
    if at.is_null() {
        return Ipv4Addr::BROADCAST;
    }
    let place = unsafe { ptr::read_unaligned(at.cast::<libc::sockaddr_in>()) };
    Ipv4Addr::from(place.sin_addr.s_addr.to_ne_bytes())
}

unsafe fn mac(at: *const libc::sockaddr_dl) -> Vec<u8> {
    let (name, length) = unsafe { ((*at).sdl_nlen, (*at).sdl_alen) };
    if length != 6 {
        return Vec::new();
    }
    let data = unsafe { (&raw const (*at).sdl_data).cast::<u8>() };
    let bytes = (0..6).map(|index| unsafe { data.add(usize::from(name) + index).read() });
    bytes.collect()
}
