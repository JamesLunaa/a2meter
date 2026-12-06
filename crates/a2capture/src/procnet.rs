//! Which TCP connections belong to the game process (Windows TCP table with owning PIDs).
//! Read-only: lists processes and connections, never touches the game process itself.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

pub const GAME_EXE: &str = "AION2.exe";

/// An established IPv4 connection of the game: (local, remote).
pub type Connection = (SocketAddr, SocketAddr);

#[cfg(windows)]
pub fn game_connections() -> Vec<Connection> {
    let pids = imp::pids_named(GAME_EXE);
    if pids.is_empty() {
        return Vec::new();
    }
    imp::tcp_table()
        .into_iter()
        .filter(|(pid, _, remote)| pids.contains(pid) && !remote.ip().is_loopback())
        .map(|(_, local, remote)| (local, remote))
        .collect()
}

/// Process discovery is Windows-only; elsewhere pass a BPF filter instead.
#[cfg(not(windows))]
pub fn game_connections() -> Vec<Connection> {
    Vec::new()
}

/// Decodes a port stored in network byte order in the low 16 bits.
pub fn port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}

/// Decodes an IPv4 address stored in network byte order.
pub fn addr(raw: u32) -> Ipv4Addr {
    Ipv4Addr::from(raw.to_ne_bytes())
}

pub fn endpoint(raw_addr: u32, raw_port: u32) -> SocketAddr {
    SocketAddr::V4(SocketAddrV4::new(addr(raw_addr), port(raw_port)))
}

#[cfg(windows)]
mod imp {
    use std::net::SocketAddr;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    const ESTABLISHED: u32 = 5;

    pub fn pids_named(exe: &str) -> Vec<u32> {
        let mut pids = Vec::new();
        // SAFETY: plain Win32 calls with a correctly sized PROCESSENTRY32W; the handle is closed.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return pids;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut entry) != 0;
            while ok {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                    pids.push(entry.th32ProcessID);
                }
                ok = Process32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
        }
        pids
    }

    /// (owning pid, local, remote) of every established IPv4 TCP connection.
    pub fn tcp_table() -> Vec<(u32, SocketAddr, SocketAddr)> {
        let mut size = 0u32;
        // SAFETY: first call only reports the needed size; the second gets a u32-aligned buffer
        // of that size, and rows are read within dwNumEntries.
        unsafe {
            GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                u32::from(AF_INET),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            for _ in 0..3 {
                let mut buf = vec![0u32; (size as usize).div_ceil(4) + 1];
                let mut got = (buf.len() * 4) as u32;
                let rc = GetExtendedTcpTable(
                    buf.as_mut_ptr().cast(),
                    &mut got,
                    0,
                    u32::from(AF_INET),
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                );
                if rc == 0 {
                    let table = buf.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
                    let n = (*table).dwNumEntries as usize;
                    let rows: &[MIB_TCPROW_OWNER_PID] =
                        std::slice::from_raw_parts((*table).table.as_ptr(), n);
                    return rows
                        .iter()
                        .filter(|r| r.dwState == ESTABLISHED)
                        .map(|r| {
                            (
                                r.dwOwningPid,
                                super::endpoint(r.dwLocalAddr, r.dwLocalPort),
                                super::endpoint(r.dwRemoteAddr, r.dwRemotePort),
                            )
                        })
                        .collect();
                }
                size = got; // table grew between calls: retry
            }
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_order_decoding() {
        // 203.0.113.7:7777 as the TCP table stores it on a little-endian machine
        let raw_addr = u32::from_ne_bytes([203, 0, 113, 7]);
        let raw_port = u32::from(7777u16.to_be());
        assert_eq!(
            endpoint(raw_addr, raw_port),
            "203.0.113.7:7777".parse().unwrap()
        );
    }
}
