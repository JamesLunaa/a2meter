"""Split a flow into messages (by framing scheme or per packet) with opcode guesses.
Shared by `near-marker` and `diff`."""

from dataclasses import dataclass

from a2tools.capture import Capture, Flow, load
from a2tools.framing import Scheme, detect, frame
from a2tools.reassembly import DirStream


@dataclass(slots=True)
class Message:
    direction: str
    offset: int  # in the direction's stream
    ts: float  # when the last byte arrived
    data: bytes
    header_len: int

    def opcode(self, offset: int, size: int) -> str:
        op = self.data[offset : offset + size]
        return op.hex() if len(op) == size else "?"


def split(stream: DirStream, scheme: Scheme | None) -> list[Message]:
    """Messages of one direction. `scheme=None` means one message per packet/datagram."""
    if scheme is None:
        return [
            Message(stream.direction, c.offset, c.ts, stream.data[c.offset : c.offset + c.length], 0)
            for c in stream.chunks
        ]
    return [
        Message(stream.direction, off, stream.chunk_at(off + total - 1).ts, stream.data[off : off + total], header)
        for off, header, total in frame(scheme, stream).messages
    ]


def choose_framing(stream: DirStream, spec: str) -> Scheme | None:
    """`auto`: best clean scheme, else per packet. `packet`: per packet. Else a scheme name."""
    if spec == "packet" or not stream.data:
        return None
    if spec != "auto":
        return Scheme.parse(spec)
    best = detect(stream)[0]
    return best.scheme if best.clean else None


def parse_duration(text: str) -> float:
    text = text.strip().lower()
    if text.endswith("ms"):
        return float(text[:-2]) / 1000
    return float(text.removesuffix("s"))


def parse_markers_spec(text: str, count: int) -> list[int]:
    """`3`, `1-10`, `1,4,7` or `all` → marker numbers."""
    if text == "all":
        return list(range(1, count + 1))
    out = []
    for part in text.split(","):
        lo, _, hi = part.partition("-")
        out += range(int(lo), int(hi or lo) + 1)
    for n in out:
        if not 1 <= n <= count:
            raise SystemExit(f"no marker {n} (capture has {count} markers)")
    return out


def add_message_args(p) -> None:
    p.add_argument("pcap")
    p.add_argument("--flow", type=int, help="flow number (default: the most likely game flow)")
    p.add_argument("--dir", choices=("c2s", "s2c", "both"), default="both")
    p.add_argument("--framing", default="auto", help="auto, packet, or a scheme from `a2 frames` (e.g. u16le+hdr)")
    p.add_argument("--op-offset", type=int, help="opcode position in each message (default: right after the length)")
    p.add_argument("--op-size", type=int, default=2, help="opcode size in bytes")
    p.add_argument("--max-bytes", type=int, default=48, help="bytes of each message to show")
    p.add_argument("--markers", help="markers file (default: <capture>.markers.txt)")


@dataclass
class Loaded:
    cap: Capture
    flow: Flow
    messages: list[Message]  # both directions, by time
    framing: dict[str, Scheme | None]
    op_offset: int | None
    op_size: int

    def opcode(self, m: Message) -> str:
        scheme = self.framing[m.direction]
        default = 0 if scheme is None or scheme.offset else m.header_len
        return m.opcode(default if self.op_offset is None else self.op_offset, self.op_size)

    def describe(self) -> str:
        parts = [f"{d}: {s.name if s else 'per packet'}" for d, s in self.framing.items()]
        where = "right after the length" if self.op_offset is None else f"at +{self.op_offset}"
        return f"framing {', '.join(parts)}; opcode = {self.op_size} bytes {where}"


def load_messages(args) -> Loaded:
    from a2tools.streams import candidates

    flow_n = args.flow
    if flow_n is None:
        likely = candidates(load(args.pcap))
        if not likely:
            raise SystemExit("no flow looks like game traffic; pass --flow N (see `a2 streams`)")
        flow_n = likely[0][0].index
    cap = load(args.pcap, keep={flow_n}, markers_path=args.markers)
    flow = cap.flow(flow_n)

    framing, messages = {}, []
    for stream in flow.streams():
        if args.dir not in ("both", stream.direction):
            continue
        scheme = choose_framing(stream, args.framing)
        framing[stream.direction] = scheme
        messages += split(stream, scheme)
    messages.sort(key=lambda m: m.ts)
    return Loaded(cap, flow, messages, framing, args.op_offset, args.op_size)
