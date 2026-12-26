use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_net::sockets::{Listener, Sockets};

pub struct SocketsService;

impl Sockets for SocketsService {
    fn listeners(&self, _: Caller, port: u16) -> BoxFuture<'_, Result<Vec<Listener>, Failure>> {
        Box::pin(async move { Ok(listening(port)?) })
    }
}

#[cfg(windows)]
fn listening(port: u16) -> app_system_base::Result<Vec<Listener>> {
    use std::net::Ipv4Addr;
    use windows::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR},
        NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
        },
        Networking::WinSock::AF_INET,
    };

    let mut size = 0_u32;
    let mut table: Vec<u32> = Vec::new();
    for _ in 0..8 {
        let buffer = (!table.is_empty()).then(|| table.as_mut_ptr().cast());
        let code = unsafe {
            GetExtendedTcpTable(buffer, &mut size, false, u32::from(AF_INET.0), TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        if code == NO_ERROR.0 && !table.is_empty() {
            let head = table.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
            let rows = unsafe {
                std::slice::from_raw_parts(
                    (&raw const (*head).table).cast::<MIB_TCPROW_OWNER_PID>(),
                    (*head).dwNumEntries as usize,
                )
            };
            return Ok(rows
                .iter()
                .filter(|row| u16::from_be((row.dwLocalPort & 0xffff) as u16) == port)
                .map(|row| Listener {
                    pid: row.dwOwningPid,
                    address: Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()).to_string(),
                })
                .collect());
        }
        if code != ERROR_INSUFFICIENT_BUFFER.0 && code != NO_ERROR.0 {
            break;
        }
        table = vec![0_u32; (size as usize).div_ceil(4).max(1) + 64];
        size = u32::try_from(table.len() * 4).unwrap_or(u32::MAX);
    }
    Err(app_system_base::Error::failed("the table of listening ports could not be read"))
}

#[cfg(not(windows))]
fn listening(_: u16) -> app_system_base::Result<Vec<Listener>> {
    Err(app_system_base::Error::unsupported("listening programs are only asked about on Windows"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_port_this_process_listens_on_is_found_with_its_number() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = server.local_addr().expect("address").port();
        let found = listening(port).expect("table");
        assert_eq!(
            found,
            vec![Listener {
                pid: std::process::id(),
                address: "127.0.0.1".to_owned()
            }]
        );
        drop(server);
        assert!(listening(port).expect("table").is_empty());
    }
}
