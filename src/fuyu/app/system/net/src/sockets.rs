use app_system_base::reply::in_background;
use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_net::sockets::{Listener, Listening, Sockets};

pub struct SocketsService;

impl Sockets for SocketsService {
    fn listeners(&self, _: Caller, port: u16) -> BoxFuture<'_, Result<Vec<Listener>, Failure>> {
        Box::pin(async move { Ok(listening(port)?) })
    }

    fn listening_of(&self, _: Caller, pid: u32) -> BoxFuture<'_, Result<Vec<Listening>, Failure>> {
        in_background(move || listening_of(pid))
    }
}

#[cfg(windows)]
fn listener_table(family: u16) -> app_system_base::Result<Vec<u32>> {
    use windows::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR},
        NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER},
    };

    let mut size = 0_u32;
    let mut table: Vec<u32> = Vec::new();
    for _ in 0..8 {
        let buffer = (!table.is_empty()).then(|| table.as_mut_ptr().cast());
        let code = unsafe {
            GetExtendedTcpTable(buffer, &mut size, false, u32::from(family), TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        if code == NO_ERROR.0 && !table.is_empty() {
            return Ok(table);
        }
        if code != ERROR_INSUFFICIENT_BUFFER.0 && code != NO_ERROR.0 {
            break;
        }
        table = vec![0_u32; (size as usize).div_ceil(4).max(1) + 64];
        size = u32::try_from(table.len() * 4).unwrap_or(u32::MAX);
    }
    Err(app_system_base::Error::failed("the table of listening ports could not be read"))
}

#[cfg(windows)]
fn ipv4_listeners() -> app_system_base::Result<Vec<(u32, std::net::Ipv4Addr, u16)>> {
    use windows::Win32::{
        NetworkManagement::IpHelper::{MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID},
        Networking::WinSock::AF_INET,
    };

    let table = listener_table(AF_INET.0)?;
    let head = table.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
    let rows = unsafe {
        std::slice::from_raw_parts(
            (&raw const (*head).table).cast::<MIB_TCPROW_OWNER_PID>(),
            (*head).dwNumEntries as usize,
        )
    };
    Ok(rows
        .iter()
        .map(|row| (row.dwOwningPid, row.dwLocalAddr.to_ne_bytes().into(), port_of(row.dwLocalPort)))
        .collect())
}

#[cfg(windows)]
fn ipv6_listeners() -> app_system_base::Result<Vec<(u32, std::net::Ipv6Addr, u16)>> {
    use windows::Win32::{
        NetworkManagement::IpHelper::{MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID},
        Networking::WinSock::AF_INET6,
    };

    let table = listener_table(AF_INET6.0)?;
    let head = table.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>();
    let rows = unsafe {
        std::slice::from_raw_parts(
            (&raw const (*head).table).cast::<MIB_TCP6ROW_OWNER_PID>(),
            (*head).dwNumEntries as usize,
        )
    };
    Ok(rows
        .iter()
        .map(|row| (row.dwOwningPid, row.ucLocalAddr.into(), port_of(row.dwLocalPort)))
        .collect())
}

#[cfg(windows)]
fn port_of(raw: u32) -> u16 {
    u16::from_be((raw & 0xffff) as u16)
}

#[cfg(windows)]
fn listening(port: u16) -> app_system_base::Result<Vec<Listener>> {
    Ok(ipv4_listeners()?
        .into_iter()
        .filter(|(_, _, at)| *at == port)
        .map(|(pid, address, _)| Listener::new(pid, address.to_string()))
        .collect())
}

#[cfg(windows)]
fn listening_of(pid: u32) -> app_system_base::Result<Vec<Listening>> {
    let v4 = ipv4_listeners()?.into_iter().map(|(owner, address, port)| (owner, address.to_string(), port));
    let v6 = ipv6_listeners()?.into_iter().map(|(owner, address, port)| (owner, address.to_string(), port));
    Ok(ordered(
        v4.chain(v6)
            .filter(|(owner, _, _)| *owner == pid)
            .map(|(_, address, port)| Listening::new(address, port))
            .collect(),
    ))
}

#[cfg(not(windows))]
fn listening(_: u16) -> app_system_base::Result<Vec<Listener>> {
    Err(app_system_base::Error::unsupported("listening programs are only asked about on Windows"))
}

#[cfg(target_os = "macos")]
fn listening_of(pid: u32) -> app_system_base::Result<Vec<Listening>> {
    use std::process::{Command, Stdio};

    if pid == 0 {
        return Ok(Vec::new());
    }
    let output = Command::new("/usr/sbin/lsof")
        .args(["-w", "-nP", "-a", "-p", &pid.to_string(), "-iTCP", "-sTCP:LISTEN", "-Fnt"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| app_system_base::Error::failed(error.to_string()))?;
    let found_nothing = output.status.code() == Some(1) && output.stderr.is_empty();
    if !output.status.success() && !found_nothing {
        return Err(app_system_base::Error::failed("the listening ports could not be read"));
    }
    Ok(from_lsof(&String::from_utf8_lossy(&output.stdout)))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn listening_of(_: u32) -> app_system_base::Result<Vec<Listening>> {
    Err(app_system_base::Error::unsupported("listening ports are only asked about on Windows and macOS"))
}

#[cfg(any(target_os = "macos", test))]
fn from_lsof(text: &str) -> Vec<Listening> {
    let mut is_v6 = false;
    let mut found = Vec::new();
    for line in text.lines() {
        if let Some(kind) = line.strip_prefix('t') {
            is_v6 = kind == "IPv6";
            continue;
        }
        let Some((host, port)) = line.strip_prefix('n').and_then(|name| name.rsplit_once(':')) else {
            continue;
        };
        let Ok(port) = port.parse() else { continue };
        let address = match host {
            "*" if is_v6 => "::",
            "*" => "0.0.0.0",
            other => other.trim_start_matches('[').trim_end_matches(']'),
        };
        found.push(Listening::new(address.to_owned(), port));
    }
    ordered(found)
}

#[cfg(any(windows, target_os = "macos", test))]
fn ordered(mut found: Vec<Listening>) -> Vec<Listening> {
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_lsof_prints_is_read_with_the_family_of_each_socket() {
        let text = "p42\nf3\ntIPv4\nn127.0.0.1:62602\nf4\ntIPv4\nn*:7000\nf5\ntIPv6\nn*:7000\nf6\ntIPv6\nn[::1]:80\n";
        let at = |address: &str, port| Listening::new(address.to_owned(), port);
        assert_eq!(
            from_lsof(text),
            [at("0.0.0.0", 7000), at("127.0.0.1", 62602), at("::", 7000), at("::1", 80)]
        );
        assert!(from_lsof("").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_port_this_process_listens_on_is_found_with_its_number() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = server.local_addr().expect("address").port();
        let found = listening(port).expect("table");
        assert_eq!(
            found,
            vec![Listener::new(std::process::id(), "127.0.0.1".to_owned())]
        );
        drop(server);
        assert!(listening(port).expect("table").is_empty());
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_ports_of_a_process_are_found_and_go_when_closed() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = server.local_addr().expect("address").port();
        let asked = Listening::new("127.0.0.1".to_owned(), port);
        assert!(listening_of(std::process::id()).expect("ports").contains(&asked));
        drop(server);
        assert!(!listening_of(std::process::id()).expect("ports").contains(&asked));
        assert!(listening_of(0).expect("no such process").is_empty());
    }
}
