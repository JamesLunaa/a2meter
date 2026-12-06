"""`a2 near-marker`: messages around a marker, grouped by opcode guess."""

from collections import Counter, defaultdict

from a2tools.fmt import ARROW
from a2tools.messages import add_message_args, load_messages, parse_duration, parse_markers_spec


def add_parser(sub) -> None:
    p = sub.add_parser("near-marker", help="messages around a marker, grouped by opcode guess")
    add_message_args(p)
    p.add_argument("--marker", required=True, help="marker number, or several: 1-10, 1,3,5, all")
    p.add_argument("--window", default="500ms", help="± time around the marker (e.g. 500ms, 1s)")
    p.set_defaults(func=run)


def run(args) -> int:
    ld = load_messages(args)
    if not ld.cap.markers:
        raise SystemExit("no markers file found (expected <capture>.markers.txt, or pass --markers)")
    numbers = parse_markers_spec(args.marker, len(ld.cap.markers))
    window = parse_duration(args.window)
    in_flow = Counter((m.direction, ld.opcode(m)) for m in ld.messages)

    print(ld.flow.label())
    print(ld.describe())
    if len(numbers) == 1:
        show_one(ld, ld.cap.markers[numbers[0] - 1], window, in_flow, args.max_bytes)
    else:
        show_many(ld, [ld.cap.markers[n - 1] for n in numbers], window, in_flow)
    return 0


def near(ld, marker, window):
    return [m for m in ld.messages if abs(m.ts - marker.ts) <= window]


def show_one(ld, marker, window, in_flow, max_bytes) -> None:
    msgs = near(ld, marker, window)
    print(f"\n{marker.name()} at {ld.cap.rel(marker.ts):+.3f}s, window ±{window:.3f}s: {len(msgs)} messages")
    groups = defaultdict(list)
    for m in msgs:
        groups[(m.direction, ld.opcode(m))].append(m)
    for (direction, op), ms in groups.items():
        sizes = sorted({len(m.data) for m in ms})
        size_text = ",".join(map(str, sizes[:6])) + ("…" if len(sizes) > 6 else "")
        print(f"\n{ARROW[direction]} {op}  ×{len(ms)} here, ×{in_flow[(direction, op)]} in flow, sizes {size_text}")
        for m in ms:
            shown = m.data[:max_bytes].hex(" ") + (" …" if len(m.data) > max_bytes else "")
            print(f"  {m.ts - marker.ts:+.3f}s {len(m.data):5}B  {shown}")


def show_many(ld, markers, window, in_flow) -> None:
    """Which opcodes show up near (almost) every marker? Rare-elsewhere ones sort first."""
    hit_markers = Counter()
    in_windows = Counter()
    for marker in markers:
        keys = [(m.direction, ld.opcode(m)) for m in near(ld, marker, window)]
        in_windows.update(keys)
        hit_markers.update(set(keys))
    print(f"\n{len(markers)} markers, window ±{window:.3f}s")
    print(f"  {'dir':4} {'opcode':8} {'markers':>8} {'in windows':>10} {'in flow':>8}")
    ranked = sorted(hit_markers, key=lambda k: (-hit_markers[k], in_flow[k] / max(in_windows[k], 1)))
    for key in ranked:
        direction, op = key
        print(f"  {ARROW[direction]:4} {op:8} {hit_markers[key]:>4}/{len(markers):<3} {in_windows[key]:>10} {in_flow[key]:>8}")
