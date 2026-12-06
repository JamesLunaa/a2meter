"""Length-prefixed message framing: schemes, parsing and detection."""

import re
import statistics
from dataclasses import dataclass, field

from a2tools.reassembly import DirStream

KINDS = {"u16le": (2, "little"), "u16be": (2, "big"), "u32le": (4, "little"), "u32be": (4, "big"), "varint": (0, "")}
SCHEME_RE = re.compile(r"^(u16le|u16be|u32le|u32be|varint)(\+hdr)?(?:@(\d+))?$")
SYNC_SEARCH = 2048
SYNC_NEED = 5


@dataclass(frozen=True)
class Scheme:
    """`[offset bytes][length field][rest]`. `inclusive`: the length counts the whole
    message including the header; otherwise it counts only the bytes after the length field."""

    kind: str
    inclusive: bool = False
    offset: int = 0
    max_len: int = 1 << 20

    @property
    def name(self) -> str:
        return self.kind + ("+hdr" if self.inclusive else "") + (f"@{self.offset}" if self.offset else "")

    @classmethod
    def parse(cls, text: str) -> "Scheme":
        m = SCHEME_RE.match(text)
        if not m:
            raise ValueError(f"bad framing {text!r} (e.g. u16le, u32be+hdr, varint@2)")
        return cls(m[1], bool(m[2]), int(m[3] or 0))

    def read(self, data: bytes, pos: int) -> tuple[int, int] | None:
        """(header length, total message length) at `pos`, or None if invalid."""
        p = pos + self.offset
        size, order = KINDS[self.kind]
        if size:
            if p + size > len(data):
                return None
            value = int.from_bytes(data[p : p + size], order)
            header = self.offset + size
        else:
            value = shift = 0
            for i in range(5):
                if p + i >= len(data):
                    return None
                b = data[p + i]
                value |= (b & 0x7F) << shift
                shift += 7
                if not b & 0x80:
                    break
            else:
                return None
            header = self.offset + i + 1
        total = value if self.inclusive else header + value
        if total <= header or total > self.max_len:
            return None
        return header, total


def all_schemes(offsets=(0, 2, 4)) -> list[Scheme]:
    return [Scheme(k, inc, off) for off in offsets for k in KINDS for inc in (False, True)]


@dataclass
class Framed:
    scheme: Scheme
    messages: list[tuple[int, int, int]] = field(default_factory=list)  # (offset, header, total)
    skipped: int = 0  # bytes that couldn't be framed (before a sync point)
    resyncs: int = 0
    tail: int = 0  # incomplete message at the end of the data
    aligned: float = 0.0  # TCP: packet starts on a message boundary; UDP: datagrams exactly filled
    span: int = 0  # bytes analyzed

    @property
    def coverage(self) -> float:
        return sum(m[2] for m in self.messages) / self.span if self.span else 0.0

    @property
    def score(self) -> float:
        return self.aligned * self.coverage

    @property
    def clean(self) -> bool:
        return self.coverage >= 0.98 and self.aligned >= 0.6

    def sizes(self) -> str:
        if not self.messages:
            return "-"
        s = [m[2] for m in self.messages]
        return f"{min(s)}/{int(statistics.median(s))}/{max(s)}"


def walk(scheme: Scheme, data: bytes, pos: int, end: int, limit: int | None = None):
    """Parse messages from `pos` until an invalid header. Returns (messages, stop, truncated)."""
    msgs = []
    while pos < end and (limit is None or len(msgs) < limit):
        r = scheme.read(data, pos)
        if r is None:
            return msgs, pos, end - pos < scheme.offset + 5
        header, total = r
        if pos + total > end:
            return msgs, pos, True
        msgs.append((pos, header, total))
        pos += total
    return msgs, pos, False


def sync(scheme: Scheme, data: bytes, pos: int, end: int) -> int | None:
    """First position from which SYNC_NEED messages parse (or the rest of the data does)."""
    for s in range(pos, min(end, pos + SYNC_SEARCH)):
        msgs, stop, truncated = walk(scheme, data, s, end, SYNC_NEED)
        if len(msgs) >= SYNC_NEED or (msgs and (stop == end or truncated)):
            return s
    return None


def frame_tcp(scheme: Scheme, stream: DirStream, limit: int | None = None) -> Framed:
    data = stream.data[:limit] if limit else stream.data
    out = Framed(scheme, span=len(data))
    bounds = [g.offset for g in stream.gaps if g.offset < len(data)] + [len(data)]
    start = 0
    for end in bounds:
        pos = start
        while pos < end:
            s = sync(scheme, data, pos, end)
            if s is None:
                out.skipped += end - pos
                break
            if s != pos and out.messages:
                out.resyncs += 1
            out.skipped += s - pos
            msgs, pos, truncated = walk(scheme, data, s, end)
            out.messages += msgs
            if truncated:
                out.tail += end - pos
                break
        start = end

    starts = {m[0] for m in out.messages}
    chunk_starts = [c.offset for c in stream.chunks if c.offset < len(data)]
    out.aligned = sum(c in starts for c in chunk_starts) / len(chunk_starts) if chunk_starts else 0.0
    return out


def frame_udp(scheme: Scheme, stream: DirStream, limit: int | None = None) -> Framed:
    """Each datagram must hold whole messages exactly."""
    out = Framed(scheme)
    exact = 0
    chunks = [c for c in stream.chunks if not limit or c.offset < limit]
    for c in chunks:
        end = c.offset + c.length
        out.span += c.length
        msgs, stop, _ = walk(scheme, stream.data, c.offset, end)
        if stop == end:
            exact += 1
            out.messages += msgs
        else:
            out.skipped += c.length
    out.aligned = exact / len(chunks) if chunks else 0.0
    return out


def frame(scheme: Scheme, stream: DirStream, limit: int | None = None) -> Framed:
    return (frame_udp if stream.datagrams else frame_tcp)(scheme, stream, limit)


def detect(stream: DirStream, limit: int | None = 2 << 20, schemes: list[Scheme] | None = None) -> list[Framed]:
    """Try every scheme; best first."""
    results = [frame(s, stream, limit) for s in schemes or all_schemes()]
    results.sort(key=lambda f: (f.score, len(f.messages)), reverse=True)
    return results
