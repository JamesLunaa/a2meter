"""Build small synthetic pcap/pcapng files for tests."""

import socket
from pathlib import Path

import dpkt

SYN, ACK, PSH = dpkt.tcp.TH_SYN, dpkt.tcp.TH_ACK, dpkt.tcp.TH_PUSH


def _ip(src: str, dst: str, proto: int, l4) -> dpkt.Packet:
    if ":" in src:
        return dpkt.ip6.IP6(
            src=socket.inet_pton(socket.AF_INET6, src), dst=socket.inet_pton(socket.AF_INET6, dst),
            nxt=proto, hlim=64, data=l4, plen=len(bytes(l4)),
        )  # fmt: skip
    return dpkt.ip.IP(
        src=socket.inet_aton(src), dst=socket.inet_aton(dst), p=proto, ttl=64, data=l4,
    )  # fmt: skip


def _eth(ip) -> bytes:
    etype = dpkt.ethernet.ETH_TYPE_IP6 if isinstance(ip, dpkt.ip6.IP6) else dpkt.ethernet.ETH_TYPE_IP
    return bytes(dpkt.ethernet.Ethernet(src=b"\x02" * 6, dst=b"\x04" * 6, type=etype, data=ip))


def tcp_frame(src, dst, seq, payload=b"", flags=ACK | PSH, ack=0) -> bytes:
    tcp = dpkt.tcp.TCP(sport=src[1], dport=dst[1], seq=seq % 2**32, ack=ack, flags=flags, data=payload)
    return _eth(_ip(src[0], dst[0], dpkt.ip.IP_PROTO_TCP, tcp))


def udp_frame(src, dst, payload) -> bytes:
    udp = dpkt.udp.UDP(sport=src[1], dport=dst[1], data=payload)
    udp.ulen = len(bytes(udp))
    return _eth(_ip(src[0], dst[0], dpkt.ip.IP_PROTO_UDP, udp))


def write(path: Path, frames: list[tuple[float, bytes]], ng: bool = False) -> Path:
    with path.open("wb") as f:
        writer = dpkt.pcapng.Writer(f) if ng else dpkt.pcap.Writer(f)
        for ts, frame in frames:
            writer.writepkt(frame, ts=ts)
    return path


class TcpConn:
    """A TCP connection that tracks sequence numbers. Frames go to `self.frames`."""

    def __init__(self, client, server, t0=1000.0, isn_c=1000, isn_s=5000):
        self.ends = {"c2s": (client, server), "s2c": (server, client)}
        self.seq = {"c2s": isn_c, "s2c": isn_s}
        self.t = t0
        self.frames: list[tuple[float, bytes]] = []

    def tick(self, dt=0.01) -> float:
        self.t += dt
        return self.t

    def handshake(self):
        c, s = self.ends["c2s"]
        self.frames.append((self.tick(), tcp_frame(c, s, self.seq["c2s"], flags=SYN)))
        self.frames.append((self.tick(), tcp_frame(s, c, self.seq["s2c"], flags=SYN | ACK)))
        self.seq = {k: v + 1 for k, v in self.seq.items()}
        return self

    def send(self, direction, payload, advance=True, seq=None, ts=None) -> int:
        """Send `payload`; return its sequence number. `seq` overrides (for retransmits)."""
        src, dst = self.ends[direction]
        seq = self.seq[direction] if seq is None else seq
        self.frames.append((ts if ts is not None else self.tick(), tcp_frame(src, dst, seq, payload)))
        if advance:
            self.seq[direction] = seq + len(payload)
        return seq
