//! Live capture (Npcap on Windows, libpcap elsewhere). Receive-only: nothing is ever sent.
//!
//! On Windows the capture filter follows the game: it only lets through TCP traffic to the
//! servers `AION2.exe` is connected to, re-checked every couple of seconds. A zone change
//! (e.g. entering a dungeon) can open a connection to a new server and send your character's
//! identity in its first packets, before the next re-check, so the filter also lets through
//! the servers' /16 networks and ports. Elsewhere, pass a BPF filter.

use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant};

use a2proto::Message;

use crate::procnet::{self, Connection};
use crate::{FlowStats, GameStreams, packet, timestamp_ms};

const REFRESH: Duration = Duration::from_secs(2);
const POLL_BUDGET: Duration = Duration::from_millis(200);
/// A BPF program that matches nothing (used while no game connection is known).
const MATCH_NOTHING: &str = "less 0";

pub struct Live {
    cap: pcap::Capture<pcap::Active>,
    link: i32,
    device: String,
    streams: GameStreams,
    save: Option<pcap::Savefile>,
    follow_game: bool,
    servers: Vec<IpAddr>,
    filter: String,
    last_refresh: Instant,
    pub packets: u64,
}

/// "name — description [addresses]" for every capture device.
pub fn list_devices() -> Result<Vec<String>, String> {
    let devices = pcap::Device::list().map_err(|e| format!("can't list capture devices: {e}"))?;
    Ok(devices
        .into_iter()
        .map(|d| {
            let addrs: Vec<String> = d.addresses.iter().map(|a| a.addr.to_string()).collect();
            format!(
                "{} — {} [{}]",
                d.name,
                d.desc.unwrap_or_default(),
                addrs.join(", ")
            )
        })
        .collect())
}

fn find_device(wanted: Option<&str>, game: &[Connection]) -> Result<pcap::Device, String> {
    let devices = pcap::Device::list().map_err(|e| format!("can't list capture devices: {e}"))?;
    if let Some(w) = wanted {
        let w_low = w.to_lowercase();
        return devices
            .into_iter()
            .find(|d| {
                d.name == w
                    || d.desc
                        .as_deref()
                        .is_some_and(|x| x.to_lowercase().contains(&w_low))
            })
            .ok_or_else(|| format!("no capture device matches {w:?} (see --list-devices)"));
    }
    // the adapter that owns the game connection's local address
    if let Some((local, _)) = game.first()
        && let Some(d) = devices
            .iter()
            .find(|d| d.addresses.iter().any(|a| a.addr == local.ip()))
    {
        return Ok(d.clone());
    }
    pcap::Device::lookup()
        .ok()
        .flatten()
        .or_else(|| {
            devices
                .into_iter()
                .find(|d| !d.flags.is_loopback() && !d.addresses.is_empty())
        })
        .ok_or_else(|| "no usable capture device found (see --list-devices)".into())
}

/// Lets through the game servers, their /16 networks (IPv4) and their ports, so a new server
/// of the same game is seen from its first packet. Other traffic that matches is dropped by
/// the game-flow detection in [`GameStreams`].
fn server_filter(servers: &[SocketAddr]) -> String {
    if servers.is_empty() {
        return MATCH_NOTHING.into();
    }
    let mut terms: Vec<String> = servers
        .iter()
        .map(|s| match s.ip() {
            IpAddr::V4(ip) => {
                let [a, b, ..] = ip.octets();
                format!("net {a}.{b}.0.0/16")
            }
            IpAddr::V6(ip) => format!("host {ip}"),
        })
        .chain(servers.iter().map(|s| format!("port {}", s.port())))
        .collect();
    terms.sort();
    terms.dedup();
    format!("tcp and ({})", terms.join(" or "))
}

fn remotes(conns: &[Connection]) -> Vec<SocketAddr> {
    conns.iter().map(|(_, remote)| *remote).collect()
}

fn servers_of(conns: &[Connection]) -> Vec<IpAddr> {
    let mut v: Vec<IpAddr> = conns.iter().map(|(_, remote)| remote.ip()).collect();
    v.sort();
    v.dedup();
    v
}

impl Live {
    /// Opens a capture. `game` are the game's current connections (from [`procnet`]); with
    /// `filter = None` the filter follows them. `record` writes every captured packet to a file.
    pub fn open(
        device: Option<&str>,
        filter: Option<&str>,
        game: &[Connection],
        record: Option<&Path>,
    ) -> Result<Self, String> {
        let dev = find_device(device, game)?;
        let name = format!("{} ({})", dev.desc.clone().unwrap_or_default(), dev.name);
        let mut cap = pcap::Capture::from_device(dev)
            .and_then(|c| {
                c.promisc(false)
                    .snaplen(65_535)
                    .timeout(250)
                    .immediate_mode(true)
                    .buffer_size(16 << 20)
                    .open()
            })
            .map_err(|e| format!("can't open capture on {name}: {e}"))?;
        let follow_game = filter.is_none();
        let servers = servers_of(game);
        let expr = filter.map_or_else(|| server_filter(&remotes(game)), str::to_owned);
        cap.filter(&expr, true)
            .map_err(|e| format!("bad capture filter {expr:?}: {e}"))?;
        let save = record
            .map(|p| {
                cap.savefile(p)
                    .map_err(|e| format!("can't create recording {}: {e}", p.display()))
            })
            .transpose()?;
        let link = cap.get_datalink().0;
        Ok(Self {
            cap,
            link,
            device: name,
            streams: GameStreams::new(),
            save,
            follow_game,
            servers,
            filter: expr,
            last_refresh: Instant::now(),
            packets: 0,
        })
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    /// Game servers the filter currently lets through.
    pub fn servers(&self) -> &[IpAddr] {
        &self.servers
    }

    pub fn flows(&self) -> Vec<FlowStats> {
        self.streams.stats()
    }

    /// Reads what has arrived (for up to ~200 ms) and appends decoded game messages to `out`.
    pub fn poll(&mut self, out: &mut Vec<(i64, Message)>) -> Result<(), String> {
        if self.follow_game && self.last_refresh.elapsed() >= REFRESH {
            self.refresh()?;
        }
        let started = Instant::now();
        while started.elapsed() < POLL_BUDGET {
            let pkt = match self.cap.next_packet() {
                Ok(p) => p,
                Err(pcap::Error::TimeoutExpired) => break,
                Err(e) => return Err(format!("capture failed: {e}")),
            };
            self.packets += 1;
            if let Some(save) = self.save.as_mut() {
                save.write(&pkt);
            }
            let ts_ms = timestamp_ms(pkt.header);
            if let Some(p) = packet::parse(self.link, pkt.data, ts_ms) {
                self.streams.push(&p, out);
            }
        }
        Ok(())
    }

    fn refresh(&mut self) -> Result<(), String> {
        self.last_refresh = Instant::now();
        let conns = procnet::game_connections();
        // keep the last known servers if the game briefly has no connection (zone change)
        if conns.is_empty() {
            return Ok(());
        }
        self.servers = servers_of(&conns);
        let expr = server_filter(&remotes(&conns));
        if expr != self.filter {
            self.cap
                .filter(&expr, true)
                .map_err(|e| format!("bad capture filter {expr:?}: {e}"))?;
            self.filter = expr;
        }
        Ok(())
    }

    /// Writes buffered recording data to disk.
    pub fn flush(&mut self) {
        if let Some(save) = self.save.as_mut() {
            let _ = save.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters() {
        assert_eq!(server_filter(&[]), MATCH_NOTHING);
        let conns: [Connection; 3] = [
            (
                "192.168.1.2:5000".parse().unwrap(),
                "203.0.113.7:7777".parse().unwrap(),
            ),
            (
                "192.168.1.2:5001".parse().unwrap(),
                "203.0.113.7:7778".parse().unwrap(),
            ),
            (
                "192.168.1.2:5002".parse().unwrap(),
                "[2001:db8::1]:7777".parse().unwrap(),
            ),
        ];
        assert_eq!(
            server_filter(&remotes(&conns)),
            "tcp and (host 2001:db8::1 or net 203.0.0.0/16 or port 7777 or port 7778)"
        );
        let a: IpAddr = "203.0.113.7".parse().unwrap();
        let b: IpAddr = "2001:db8::1".parse().unwrap();
        assert_eq!(servers_of(&conns), vec![a, b]);
    }
}
