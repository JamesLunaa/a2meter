"""Read pcap/pcapng files into TCP/UDP flows."""

import ipaddress
import socket
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path
from typing import Literal

import dpkt

from a2tools.markers import Marker, default_markers_path, load_markers
from a2tools.reassembly import DirStream, Segment, collect_udp, reassemble_tcp

PCAPNG_MAGIC = b"\x0a\x0d\x0d\x0a"
TCP_SYN = dpkt.tcp.TH_SYN
TCP_ACK = dpkt.tcp.TH_ACK

Endpoint = tuple[str, int]
Keep = Literal["all"] | set[int] | None


def fmt_endpoint(ep: Endpoint) -> str:
    ip, port = ep
    return f"[{ip}]:{port}" if ":" in ip else f"{ip}:{port}"


# LAN / loopback / link-local only (ipaddress.is_private also covers documentation ranges).
LOCAL_NETS = [
    ipaddress.ip_network(n)
    for n in ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "127.0.0.0/8", "169.254.0.0/16",
              "fc00::/7", "fe80::/10", "::1/128")
]  # fmt: skip


def is_private(ip: str) -> bool:
    addr = ipaddress.ip_address(ip)
    return any(addr in net for net in LOCAL_NETS)


@dataclass(eq=False)
class Flow:
    """One TCP connection or UDP 4-tuple. Side 0 (`a`) sent the first packet seen."""

    index: int  # 1-based, by first appearance
    proto: str  # "TCP" or "UDP"
    a: Endpoint
    b: Endpoint
    first_ts: float
    last_ts: float = 0.0
    packets: list[int] = field(default_factory=lambda: [0, 0])  # sent by a, by b
    payload_packets: list[int] = field(default_factory=lambda: [0, 0])
    payload_bytes: list[int] = field(default_factory=lambda: [0, 0])
    syn_from: int | None = None
    segments: list[list[Segment]] | None = None  # only for flows kept by load()
    _streams: tuple[DirStream, DirStream] | None = None

    @property
    def client_side(self) -> int:
        if self.syn_from is not None:
            return self.syn_from
        a_priv, b_priv = is_private(self.a[0]), is_private(self.b[0])
        if a_priv != b_priv:
            return 0 if a_priv else 1
        return 0 if self.a[1] > self.b[1] else 1  # higher port is usually ephemeral

    @property
    def client(self) -> Endpoint:
        return (self.a, self.b)[self.client_side]

    @property
    def server(self) -> Endpoint:
        return (self.a, self.b)[1 - self.client_side]

    def stat(self, name: str, direction: str) -> int:
        """`stat("payload_bytes", "c2s")` etc."""
        side = self.client_side if direction == "c2s" else 1 - self.client_side
        return getattr(self, name)[side]

    @property
    def duration(self) -> float:
        return self.last_ts - self.first_ts

    def label(self) -> str:
        return f"#{self.index} {self.proto} {fmt_endpoint(self.client)} → {fmt_endpoint(self.server)}"

    def streams(self) -> tuple[DirStream, DirStream]:
        """(client→server, server→client) byte streams."""
        if self.segments is None:
            raise RuntimeError(f"flow #{self.index} was not kept when loading")
        if self._streams is None:
            build = reassemble_tcp if self.proto == "TCP" else collect_udp
            c = self.client_side
            self._streams = (build("c2s", self.segments[c]), build("s2c", self.segments[1 - c]))
        return self._streams


@dataclass
class Capture:
    path: Path
    flows: list[Flow]
    start_ts: float
    end_ts: float
    packets: int
    skipped: Counter
    markers: list[Marker]

    @property
    def duration(self) -> float:
        return self.end_ts - self.start_ts

    def flow(self, index: int) -> Flow:
        if not 1 <= index <= len(self.flows):
            raise SystemExit(f"no flow #{index} (capture has {len(self.flows)} flows; see `a2 streams`)")
        return self.flows[index - 1]

    def rel(self, ts: float) -> float:
        return ts - self.start_ts


def _network_layer(linktype: int, buf: bytes):
    if linktype == dpkt.pcap.DLT_EN10MB:
        return dpkt.ethernet.Ethernet(buf).data
    if linktype in (dpkt.pcap.DLT_NULL, dpkt.pcap.DLT_LOOP):
        return dpkt.loopback.Loopback(buf).data
    if linktype in (12, 14, 101, 228, 229):  # raw IP variants
        return dpkt.ip6.IP6(buf) if buf[0] >> 4 == 6 else dpkt.ip.IP(buf)
    if linktype == dpkt.pcap.DLT_LINUX_SLL:
        return dpkt.sll.SLL(buf).data
    if linktype == 276:
        return dpkt.sll2.SLL2(buf).data
    raise SystemExit(f"unsupported link type {linktype}")


def _open_reader(f):
    magic = f.read(4)
    f.seek(0)
    return dpkt.pcapng.Reader(f) if magic == PCAPNG_MAGIC else dpkt.pcap.Reader(f)


def load(path: str | Path, keep: Keep = None, markers_path: str | Path | None = None) -> Capture:
    """Read a capture. `keep` selects flows whose packets are stored for reassembly."""
    path = Path(path)
    flows: dict[tuple, Flow] = {}
    skipped: Counter = Counter()
    start_ts = end_ts = 0.0
    count = 0

    with path.open("rb") as f:
        reader = _open_reader(f)
        linktype = reader.datalink()
        for ts, buf in reader:
            ts = float(ts)
            if count == 0:
                start_ts = ts
            end_ts = max(end_ts, ts)
            count += 1
            try:
                ip = _network_layer(linktype, buf)
            except (dpkt.UnpackError, IndexError):
                skipped["undecodable"] += 1
                continue
            if isinstance(ip, dpkt.ip.IP):
                if ip.mf or ip.offset:
                    skipped["ip fragment"] += 1
                    continue
                family = socket.AF_INET
            elif isinstance(ip, dpkt.ip6.IP6):
                family = socket.AF_INET6
            else:
                skipped["non-ip"] += 1
                continue

            l4 = ip.data
            if isinstance(l4, dpkt.tcp.TCP):
                proto, seq, flags = "TCP", l4.seq, l4.flags
            elif isinstance(l4, dpkt.udp.UDP):
                proto, seq, flags = "UDP", 0, 0
            else:
                skipped["other ip protocol"] += 1
                continue
            payload = bytes(l4.data)
            src = (socket.inet_ntop(family, ip.src), l4.sport)
            dst = (socket.inet_ntop(family, ip.dst), l4.dport)

            key = (proto, *sorted((src, dst)))
            flow = flows.get(key)
            if flow is None:
                flow = Flow(len(flows) + 1, proto, src, dst, ts)
                if keep == "all" or (keep and flow.index in keep):
                    flow.segments = [[], []]
                flows[key] = flow
            side = 0 if src == flow.a else 1
            flow.last_ts = ts
            flow.packets[side] += 1
            if payload:
                flow.payload_packets[side] += 1
                flow.payload_bytes[side] += len(payload)
            if flags & TCP_SYN and not flags & TCP_ACK and flow.syn_from is None:
                flow.syn_from = side
            if flow.segments is not None and (payload or flags & TCP_SYN):
                flow.segments[side].append(Segment(ts, seq, flags, payload))

    markers = load_markers(markers_path or default_markers_path(path))
    return Capture(path, list(flows.values()), start_ts, end_ts, count, skipped, markers)
