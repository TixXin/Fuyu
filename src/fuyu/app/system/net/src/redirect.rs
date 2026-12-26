use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use app_system_base::{Error, Result};
use reqwest::{
    Url,
    dns::{Addrs, Name, Resolve, Resolving},
};

use crate::proxy::{SystemSource, bare_host};

const TO_THIS_MACHINE: &str = "the server redirected to an address of this machine";

pub fn check(from: &Url, to: &Url, starts_here: bool, carries_a_body: bool) -> Result<()> {
    let ends_here = is_named_here(to) || (starts_here && from.host() == to.host());
    if ends_here && !starts_here {
        return Err(Error::failed(TO_THIS_MACHINE));
    }
    if !carries_a_body {
        return Ok(());
    }
    if starts_here && !ends_here {
        return Err(Error::failed(
            "a server of this machine redirected what was sent to it to another machine",
        ));
    }
    if from.scheme() == "https" && to.scheme() != "https" {
        return Err(Error::failed(
            "the server redirected what was sent to it to an address without encryption",
        ));
    }
    Ok(())
}

pub fn is_here(url: &Url, connected: Option<SocketAddr>) -> bool {
    is_named_here(url) || connected.is_some_and(|address| is_this_machine(address.ip()))
}

pub struct Names {
    pub system: Arc<dyn SystemSource>,
    pub only_elsewhere: bool,
}

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        let (system, only_elsewhere) = (Arc::clone(&self.system), self.only_elsewhere);
        Box::pin(async move {
            let find = move || system.resolve(name.as_str());
            let mut found = tokio::task::spawn_blocking(find).await??;
            if only_elsewhere && !found.is_empty() {
                found.retain(|address| !is_this_machine(address.ip()));
                if found.is_empty() {
                    return Err(TO_THIS_MACHINE.into());
                }
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

fn is_named_here(url: &Url) -> bool {
    let host = bare_host(url.host_str().unwrap_or_default());
    let host = host.trim_end_matches('.');
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    host.parse::<IpAddr>().is_ok_and(is_this_machine)
}

fn is_this_machine(address: IpAddr) -> bool {
    let address = address.to_canonical();
    let next_door = match address {
        IpAddr::V4(address) => address.is_link_local(),
        IpAddr::V6(address) => address.is_unicast_link_local(),
    };
    address.is_loopback() || address.is_unspecified() || next_door
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(from: &str, to: &str, carries_a_body: bool) -> bool {
        let (from, to) = (Url::parse(from).unwrap(), Url::parse(to).unwrap());
        check(&from, &to, is_here(&from, None), carries_a_body).is_ok()
    }

    #[test]
    fn a_body_never_loses_its_encryption_and_the_usual_ways_stay_open() {
        let (safe, plain) = ("https://a.example/x", "http://a.example/x");
        assert!(!allowed(safe, plain, true));
        for (from, to, carries_a_body) in [
            (safe, plain, false),
            (plain, safe, true),
            (plain, safe, false),
            (safe, "https://b.example/", true),
            (plain, "http://b.example/", true),
            (plain, "http://192.168.1.5/", true),
        ] {
            assert!(
                allowed(from, to, carries_a_body),
                "{from} {to} {carries_a_body}"
            );
        }
    }

    #[test]
    fn this_machine_and_the_others_are_kept_apart() {
        let outside = "http://a.example/";
        for here in [
            "http://localhost:1/",
            "http://localhost.:1/",
            "http://a.localhost/",
            "http://127.9.9.9/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://0.0.0.0/",
            "http://[::]/",
            "http://169.254.1.1/",
            "http://[fe80::1]/",
        ] {
            assert!(!allowed(outside, here, false), "{here}");
            assert!(!allowed(here, outside, true), "{here}");
            assert!(allowed(here, outside, false), "{here}");
            assert!(allowed(here, "https://localhost:2/", true), "{here}");
        }
    }
}
