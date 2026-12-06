"""`a2 dump`: reassembled flow as hex/ASCII per direction, interleaved with markers."""

from a2tools.capture import load
from a2tools.fmt import ARROW, hexdump


def add_parser(sub) -> None:
    p = sub.add_parser("dump", help="hex/ASCII dump of a reassembled flow, with markers")
    p.add_argument("pcap")
    p.add_argument("--flow", type=int, required=True, help="flow number from `a2 streams`")
    p.add_argument("--dir", choices=("c2s", "s2c", "both"), default="both")
    p.add_argument("--start", type=float, help="seconds from capture start")
    p.add_argument("--end", type=float, help="seconds from capture start")
    p.add_argument("--max-bytes", type=int, default=256, help="per chunk (0 = all)")
    p.add_argument("--markers", help="markers file (default: <capture>.markers.txt)")
    p.set_defaults(func=run)


def run(args) -> int:
    cap = load(args.pcap, keep={args.flow}, markers_path=args.markers)
    flow = cap.flow(args.flow)
    streams = [s for s in flow.streams() if args.dir in ("both", s.direction)]

    # (ts, kind order, tiebreak, line producer): markers first, then gaps, then data at equal ts.
    events = [(m.ts, 0, i, ("marker", m)) for i, m in enumerate(cap.markers)]
    for s in streams:
        events += [(g.ts, 1, i, ("gap", s, g)) for i, g in enumerate(s.gaps)]
        events += [(c.ts, 2, i, ("chunk", s, c)) for i, c in enumerate(s.chunks)]
    events.sort(key=lambda e: e[:3])

    print(flow.label())
    for s in flow.streams():
        extra = f", {len(s.gaps)} gaps" if s.gaps else ""
        print(f"  {ARROW[s.direction]}: {len(s.data)} bytes in {len(s.chunks)} chunks{extra}")
    print()

    for ts, _, _, event in events:
        rel = cap.rel(ts)
        if (args.start is not None and rel < args.start) or (args.end is not None and rel > args.end):
            continue
        kind = event[0]
        if kind == "marker":
            print(f"==== {event[1].name()} {rel:+.6f}s ====")
        elif kind == "gap":
            _, s, g = event
            print(f"!! {ARROW[s.direction]} gap: {g.missing} bytes missing before @{g.offset:#x}")
        else:
            _, s, c = event
            data = s.data[c.offset : c.offset + c.length]
            print(f"{rel:+.6f}s {ARROW[s.direction]} {c.length} bytes @{c.offset:#x}")
            shown = data if not args.max_bytes else data[: args.max_bytes]
            for line in hexdump(shown, c.offset):
                print("    " + line)
            if len(shown) < len(data):
                print(f"    ... {len(data) - len(shown)} more bytes")
    return 0
