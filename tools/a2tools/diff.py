"""`a2 diff`: line up messages that share an opcode guess and show which bytes change."""

import struct
import sys
from collections import defaultdict

from a2tools.fmt import ARROW
from a2tools.markers import marker_ref
from a2tools.messages import add_message_args, load_messages, parse_duration, parse_markers_spec

FIELD_TYPES = {
    "u8": "<B", "i8": "<b",
    "u16le": "<H", "u16be": ">H", "i16le": "<h", "i16be": ">h",
    "u32le": "<I", "u32be": ">I", "i32le": "<i", "i32be": ">i",
    "u64le": "<Q", "u64be": ">Q", "i64le": "<q", "i64be": ">q",
    "f32le": "<f", "f32be": ">f", "f64le": "<d", "f64be": ">d",
}  # fmt: skip
DIM, BOLD, RESET = "\x1b[2m", "\x1b[1m", "\x1b[0m"


def add_parser(sub) -> None:
    p = sub.add_parser("diff", help="compare messages with the same opcode guess; show changing bytes")
    add_message_args(p)
    p.add_argument("--opcode", help="opcode guess (hex) to compare; omit for a table of opcodes")
    p.add_argument("--marker", help="only messages near these markers: 3, 1-10, all")
    p.add_argument("--window", default="500ms", help="± time around each marker")
    p.add_argument("--field", action="append", default=[], help="decode a field per row, e.g. 8:u32le (repeatable)")
    p.add_argument("--limit", type=int, default=40, help="rows to show")
    p.set_defaults(func=run)


def parse_field(text: str) -> tuple[int, str]:
    off, _, kind = text.partition(":")
    if kind not in FIELD_TYPES:
        raise SystemExit(f"bad --field {text!r}: use OFFSET:TYPE, TYPE one of {', '.join(FIELD_TYPES)}")
    return int(off, 0), kind


def decode(data: bytes, off: int, kind: str) -> str:
    fmt = FIELD_TYPES[kind]
    size = struct.calcsize(fmt)
    if off + size > len(data):
        return "-"
    value = struct.unpack(fmt, data[off : off + size])[0]
    return f"{value:g}" if isinstance(value, float) else str(value)


def run(args) -> int:
    ld = load_messages(args)
    fields = [parse_field(f) for f in args.field]
    msgs = ld.messages
    if args.marker:
        if not ld.cap.markers:
            raise SystemExit("no markers file found (expected <capture>.markers.txt, or pass --markers)")
        window = parse_duration(args.window)
        marks = [ld.cap.markers[n - 1] for n in parse_markers_spec(args.marker, len(ld.cap.markers))]
        msgs = [m for m in msgs if any(abs(m.ts - k.ts) <= window for k in marks)]

    print(ld.flow.label())
    print(ld.describe())
    if not args.opcode:
        opcode_table(ld, msgs)
        return 0

    opcode = args.opcode.lower().removeprefix("0x")
    groups = defaultdict(list)
    for m in msgs:
        if ld.opcode(m) == opcode:
            groups[m.direction].append(m)
    if not groups:
        print(f"\nno messages with opcode {opcode}")
    for direction, ms in groups.items():
        compare(ld, direction, opcode, ms, fields, args)
    return 0


def opcode_table(ld, msgs) -> None:
    groups = defaultdict(list)
    for m in msgs:
        groups[(m.direction, ld.opcode(m))].append(m)
    print(f"\n  {'dir':4} {'opcode':8} {'count':>6} {'sizes':>11} {'constant bytes':>15}")
    for (direction, op), ms in sorted(groups.items(), key=lambda kv: -len(kv[1])):
        sizes = [len(m.data) for m in ms]
        varying = varying_positions([m.data for m in ms])
        common = min(sizes)
        const = common - sum(1 for p in varying if p < common)
        size_text = str(sizes[0]) if min(sizes) == max(sizes) else f"{min(sizes)}-{max(sizes)}"
        print(f"  {ARROW[direction]:4} {op:8} {len(ms):>6} {size_text:>11} {const:>7}/{common:<7}")
    print("\nUse --opcode XXXX to compare one of them.")


def varying_positions(rows: list[bytes]) -> dict[int, int]:
    """position -> number of distinct values, for positions that vary."""
    out = {}
    for pos in range(max(map(len, rows), default=0)):
        values = {r[pos] for r in rows if len(r) > pos}
        if len(values) > 1:
            out[pos] = len(values)
    return out


def compare(ld, direction, opcode, ms, fields, args) -> None:
    rows = [m.data[: args.max_bytes] for m in ms]
    varying = varying_positions([m.data for m in ms])
    width = max(map(len, rows))
    sizes = sorted({len(m.data) for m in ms})
    color = sys.stdout.isatty()

    print(f"\n{ARROW[direction]} {opcode}: {len(ms)} messages, sizes {','.join(map(str, sizes[:8]))}")
    print("  changing bytes: " + (", ".join(f"+{p}" for p in sorted(varying) if p < width) or "none"))
    shown = list(zip(ms, rows))[: args.limit]
    refs = [marker_ref(ld.cap.markers, m.ts) for m, _ in shown]
    ref_width = max(map(len, refs), default=0)

    def row_head(m, ref):
        return f"  {ld.cap.rel(m.ts):+10.3f}s {ref:{ref_width}} {len(m.data):4}B "

    pad = " " * len(row_head(ms[0], ""))
    print(pad + " ".join(f"{p:<2x}" if p < 256 else "··" for p in range(width)) + "   (position, hex)")
    print(pad + " ".join(("~~" if p in varying else "==") for p in range(width)) + "   (== same in all, ~~ changes)")

    for (m, row), ref in zip(shown, refs):
        head = row_head(m, ref)
        cells = []
        for p, b in enumerate(row):
            cell = f"{b:02x}"
            if color:
                cell = (BOLD + cell + RESET) if p in varying else (DIM + cell + RESET)
            cells.append(cell)
        extra = "  " + " ".join(f"{off}:{kind}={decode(m.data, off, kind)}" for off, kind in fields) if fields else ""
        print(head + " ".join(cells) + extra)
    if len(ms) > args.limit:
        print(f"  ... {len(ms) - args.limit} more (--limit)")
