"""`a2 frames`: which length-prefix framing splits the stream cleanly?"""

from a2tools.capture import load
from a2tools.fmt import ARROW, human_bytes
from a2tools.framing import all_schemes, detect


def add_parser(sub) -> None:
    p = sub.add_parser("frames", help="try length-prefix framings (u16/u32 LE/BE, varint) on a flow")
    p.add_argument("pcap")
    p.add_argument("--flow", type=int, required=True, help="flow number from `a2 streams`")
    p.add_argument("--dir", choices=("c2s", "s2c", "both"), default="both")
    p.add_argument("--offsets", default="0,2,4", help="length field positions to try (default 0,2,4)")
    p.add_argument("--limit", default="2MB", help="analyze this much of each direction (e.g. 512KB, 0 = all)")
    p.add_argument("--top", type=int, default=8, help="schemes to list")
    p.add_argument("--show", type=int, default=5, help="messages to show for the best scheme")
    p.set_defaults(func=run)


def parse_size(text: str) -> int:
    text = text.strip().upper()
    for unit, mult in (("KB", 1 << 10), ("MB", 1 << 20), ("GB", 1 << 30), ("B", 1)):
        if text.endswith(unit):
            return int(float(text[: -len(unit)]) * mult)
    return int(text)


def run(args) -> int:
    cap = load(args.pcap, keep={args.flow})
    flow = cap.flow(args.flow)
    limit = parse_size(args.limit) or None
    schemes = all_schemes(tuple(int(x) for x in args.offsets.split(",")))
    print(flow.label())

    for stream in flow.streams():
        if args.dir not in ("both", stream.direction):
            continue
        span = min(len(stream.data), limit or len(stream.data))
        unit = "datagrams" if stream.datagrams else "packets"
        print(f"\n{ARROW[stream.direction]}: analyzed {human_bytes(span)} of {human_bytes(len(stream.data))}, "
              f"{len(stream.chunks)} {unit}")  # fmt: skip
        if not stream.data:
            continue
        results = detect(stream, limit, schemes)
        align_name = "dgram-exact" if stream.datagrams else "pkt-aligned"
        header = ("scheme", "msgs", "coverage", align_name, "resyncs", "size min/med/max")
        rows = [
            (f.scheme.name, str(len(f.messages)), f"{f.coverage:.1%}", f"{f.aligned:.1%}", str(f.resyncs), f.sizes())
            for f in results[: args.top]
        ]
        widths = [max(len(r[i]) for r in [header, *rows]) for i in range(len(header))]
        for row in [header, *rows]:
            print("  " + "  ".join(c.ljust(w) if i in (0, 5) else c.rjust(w) for i, (c, w) in enumerate(zip(row, widths))))

        best = results[0]
        if best.clean:
            print(f"  verdict: {best.scheme.name} parses cleanly → use --framing {best.scheme.name}")
            ties = [f.scheme.name for f in results[1:] if f.clean and len(f.messages) == len(best.messages)]
            if ties:
                print(f"  (fits equally: {', '.join(ties)}; captures with larger messages will tell them apart)")
        elif best.aligned >= 0.3:
            print(f"  verdict: {best.scheme.name} fits partly; framing may be different or partly encrypted")
        else:
            print("  verdict: no scheme parses cleanly (encrypted/compressed, or a framing we don't try)")
        if best.messages and best.aligned >= 0.3:
            print(f"  first messages with {best.scheme.name}:")
            for off, hdr, total in best.messages[: args.show]:
                msg = stream.data[off : off + min(total, 32)]
                more = "…" if total > 32 else ""
                print(f"    @{off:#x} {total:5}B  [{msg[:hdr].hex(' ')}] {msg[hdr:].hex(' ')}{more}")
    return 0


