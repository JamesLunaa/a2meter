"""Turn TCP segments / UDP datagrams of one direction into a byte stream."""

import bisect
from dataclasses import dataclass, field

TCP_SYN = 0x02
SEQ_MOD = 1 << 32


@dataclass(slots=True)
class Segment:
    ts: float
    seq: int
    flags: int
    payload: bytes


@dataclass(slots=True)
class Chunk:
    """A run of stream bytes contributed by one packet.

    `ts` is when these bytes became readable in order: the max arrival time of
    this segment and every segment before it in the stream.
    """

    offset: int
    ts: float
    length: int


@dataclass(slots=True)
class Gap:
    """Bytes missing from the capture, located just before stream `offset`."""

    offset: int
    missing: int
    ts: float


@dataclass
class DirStream:
    direction: str  # "c2s" or "s2c"
    data: bytes = b""
    chunks: list[Chunk] = field(default_factory=list)
    gaps: list[Gap] = field(default_factory=list)
    datagrams: bool = False  # UDP: each chunk is one datagram

    def chunk_at(self, offset: int) -> Chunk:
        i = bisect.bisect_right(self.chunks, offset, key=lambda c: c.offset) - 1
        return self.chunks[max(i, 0)]


def _signed(d: int) -> int:
    d %= SEQ_MOD
    return d - SEQ_MOD if d >= SEQ_MOD // 2 else d


def reassemble_tcp(direction: str, segments: list[Segment]) -> DirStream:
    """Order segments by sequence number, drop retransmitted bytes, record gaps."""
    syn = next((s for s in segments if s.flags & TCP_SYN), None)
    data_segs = [s for s in segments if s.payload]
    stream = DirStream(direction)
    if not data_segs:
        return stream

    origin = (syn.seq + 1) if syn else data_segs[0].seq
    items = sorted(
        ((_signed(s.seq - origin) + (1 if s.flags & TCP_SYN else 0), i, s) for i, s in enumerate(data_segs)),
        key=lambda x: (x[0], x[1]),
    )
    cursor = 0 if syn else items[0][0]
    out = bytearray()
    ready_ts = float("-inf")
    for start, _, seg in items:
        end = start + len(seg.payload)
        if end <= cursor:
            continue  # retransmission of bytes we already have
        ready_ts = max(ready_ts, seg.ts)
        if start > cursor:
            stream.gaps.append(Gap(len(out), start - cursor, seg.ts))
            cursor = start
        new = seg.payload[cursor - start :]
        stream.chunks.append(Chunk(len(out), ready_ts, len(new)))
        out += new
        cursor = end
    stream.data = bytes(out)
    return stream


def collect_udp(direction: str, segments: list[Segment]) -> DirStream:
    """Concatenate datagrams in arrival order; each datagram is one chunk."""
    stream = DirStream(direction, datagrams=True)
    out = bytearray()
    for seg in segments:
        if seg.payload:
            stream.chunks.append(Chunk(len(out), seg.ts, len(seg.payload)))
            out += seg.payload
    stream.data = bytes(out)
    return stream
